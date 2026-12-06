//! `SilverStripe\Forms\FormRequestHandler` – handles the submission of a Form.
//!
//! PHP dispatches the clicked action by reflection (controller method, request handler method, form method or
//! field action). Rust has no reflection: httpSubmission() does everything up to the dispatch (method check,
//! clicked action, loadDataFrom, CSRF check, validation) and returns the action name and submitted vars; the
//! owner calls its handler for that action. A handler that fails validation returns
//! `get_validation_error_response()` (PHP: throwing a ValidationException). The session is passed in
//! (Form::getSession() is the request session).

use std::rc::Rc;

use super::form::{Form, MERGE_CLEAR_MISSING};
use super::form_action::FormAction;
use super::form_field::FieldRc;
use super::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::control::{absolute_redirect, is_site_url, join_links, urlencode, Response};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;

/// `FormRequestHandler::class`.
pub const FORM_REQUEST_HANDLER: &str = "SilverStripe\\Forms\\FormRequestHandler";

/// What httpSubmission() hands to the action handler: `$funcName` and `$vars`
#[derive(Clone, Debug)]
pub struct Submission {
    /// `$funcName`: the name of the action handler to call (None = no action).
    pub func_name: Option<String>,
    /// `$vars`: the submitted request vars.
    pub vars: PhpValue,
}

/// `SilverStripe\Forms\FormRequestHandler`: handles the submission of a Form (up to the action dispatch).
pub struct FormRequestHandler {
    /// The form being submitted.
    pub form: Rc<Form>,
    /// The form's controller: its class and, per action, `checkAccessAction()` when it has a method of that
    /// name (None = no such method)
    pub controller: Option<(String, Rc<dyn Fn(&str) -> Option<bool>>)>,
}

impl FormRequestHandler {
    /// FormRequestHandler::__construct(Form $form)
    pub fn new(form: Rc<Form>) -> FormRequestHandler {
        FormRequestHandler { form, controller: None }
    }

    /// The controller the actions are checked against (`$this->form->getController()`)
    pub fn with_controller(mut self, class: &str, check_access_action: Rc<dyn Fn(&str) -> Option<bool>>) -> FormRequestHandler {
        self.controller = Some((class.to_string(), check_access_action));
        self
    }

    /// FormRequestHandler::Link($action = null)
    pub fn link(&self, action: Option<&str>) -> Option<String> {
        Self::link_for(&self.form, action)
    }

    /// FormRequestHandler::Link() of the request handler of `form`: null for a form without a controller
    pub fn link_for(form: &Form, action: Option<&str>) -> Option<String> {
        // LeftAndMainFormRequestHandler::Link(): the extra URL segments before the action
        let mut parts = form.get_request_handler_extra();
        if let Some(a) = action.filter(|a| !a.is_empty()) {
            parts.push(a.to_string());
        }
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let joined = join_links(&parts);
        let action = joined.as_str();
        // Forms without parent controller have no link
        let link = form.get_controller_link()?;
        let base = join_links(&[&link, &form.get_name()]);
        // Join with action and decorate
        Some(join_links(&[&base, action, "/"]))
    }

    /// FormRequestHandler::handleField(): the field for `field/$FieldName!` (a data field, else any field)
    pub fn handle_field(&self, field_name: &str) -> Option<FieldRc> {
        let fields = self.form.fields();
        if let Some(f) = fields.data_field_by_name(field_name) {
            return Some(f);
        }
        // Falling back to non-data fields, e.g. tabs
        let mut field: Option<FieldRc> = None;
        fields.recursive_walk(&mut |candidate| {
            let c = candidate.borrow();
            if c.get_name() == field_name {
                field = Some(candidate.clone());
            }
            // Handle field that is managed by a ChildFieldManager (whether it's a data field or not)
            if field.is_none() {
                if let Some(m) = c.as_child_field_manager().filter(|m| m.is_managed_field(field_name)) {
                    field = m.get_managed_field_by_name(field_name);
                }
            }
        });
        field
    }

    /// FormRequestHandler::httpSubmission() up to the dispatch of the action.
    /// Err = the response to return (HTTP error, CSRF redirect or validation error response). `r` renders the
    /// form for an ajax validation error response.
    pub fn http_submission(&self, req: &HttpRequest, session: &mut Session, t: &Translator, r: Option<&Renderer>) -> Result<Submission, Response> {
        let form = &self.form;
        // Strict method check
        let mut vars = if form.get_strict_form_method_check() {
            let allowed_method = form.form_method();
            if allowed_method != req.http_method() {
                let mut r = http_error(405, &t.t("SilverStripe\\Forms\\Form.BAD_METHOD", "This form requires a {method} submission", &[("method", allowed_method.clone())]));
                r.headers.push(("allow", allowed_method));
                return Err(r);
            }
            if allowed_method == "GET" {
                req.get_vars_array()
            } else {
                req.post_vars_array()
            }
        } else {
            req.request_vars_array()
        };

        // Determine the action button clicked before loading the form, so the form validates the merged vars
        let mut func_name: Option<String> = None;
        let names: Vec<String> = vars.entries().iter().map(|(k, _)| k.to_value().to_php_string()).collect();
        for param_name in names {
            if !param_name.starts_with("action_") {
                continue;
            }
            let mut param_name = param_name;
            if let Some((name, param_vars)) = param_name.clone().split_once('?') {
                let pairs = crate::control::parse_query(param_vars);
                let new_request_params = crate::php_ops::parse_str_pairs(&pairs);
                // Submitted values take precedence, so the action name can only add values
                vars = new_request_params.merge(&vars);
                param_name = name.to_string();
            }
            // Cleanup action_, _x and _y from image fields
            let mut f = param_name["action_".len()..].to_string();
            if f.ends_with("_x") || f.ends_with("_y") {
                f.truncate(f.len() - 2);
            }
            func_name = Some(f);
            break;
        }

        // Ensure we only process saveable fields (non structural, readonly, or disabled)
        let allowed: Vec<String> = form.fields().saveable_fields().into_iter().map(|(n, _)| n).collect();
        let allowed: Vec<&str> = allowed.iter().map(String::as_str).collect();
        // Populate the form
        form.load_data_from(&vars, MERGE_CLEAR_MISSING, &allowed);
        // `$_FILES` of the file fields
        let files = req.uploaded_files();
        if !files.is_empty() {
            for (name, field) in form.fields().get_data_fields(true) {
                field.borrow_mut().receive_uploaded_files(&files, allowed.contains(&name.as_str()));
            }
        }

        // Protection against CSRF attacks
        if let Some(token) = form.get_security_token() {
            // SecurityToken::checkRequest(): the token of the session against the request var
            let posted = req.request_var(&token.name).unwrap_or_default();
            if posted != token.value || token.value.is_empty() {
                let empty = vars.get(&token.name).is_none_or(|v| !v.truthy());
                if empty {
                    return Err(http_error(
                        400,
                        &t.t(
                            "SilverStripe\\Forms\\Form.CSRF_FAILED_MESSAGE",
                            "There seems to have been a technical problem. Please click the back button, refresh your browser, and try again.",
                            &[],
                        ),
                    ));
                }
                // Clear invalid token on refresh
                form.clear_form_state(session);
                let mut data = form.get_data();
                data.remove(&token.name);
                form.set_session_data(session, data);
                form.session_error(
                    session,
                    &t.t("SilverStripe\\Forms\\Form.CSRF_EXPIRED_MESSAGE", "Your session has expired. Please re-submit the form.", &[]),
                    TYPE_ERROR,
                    CAST_TEXT,
                );
                // Return the user
                return Err(redirect_back(req));
            }
        }

        // If the action wasn't set, choose the default on the form.
        if func_name.is_none() {
            if let Some(default_action) = form.default_action() {
                func_name = default_action.borrow().as_dyn().downcast_ref::<FormAction>().map(FormAction::action_name);
            }
        }
        if let Some(f) = &func_name {
            self.set_button_clicked(f);
            // Ensure that the action is actually a button or method on the form,
            // and not just a method on the controller.
            if let Some((class, check)) = &self.controller {
                if check(f) == Some(false) && !self.check_access_action(f) {
                    return Err(http_error(403, &format!("Action \"{f}\" not allowed on controller (Class: {class})")));
                }
            }
        }

        // Or we can use the Validator attached to the form
        let result = form.validate(t);
        if !result.is_valid() {
            return Err(self.get_validation_error_response(req, session, &result, r));
        }
        Ok(Submission { func_name, vars })
    }

    /// FormRequestHandler::setButtonClicked()
    pub fn set_button_clicked(&self, func_name: &str) {
        self.form.set_button_clicked_func(Some(func_name));
    }

    /// FormRequestHandler::buttonClicked()
    pub fn button_clicked(&self) -> Option<FieldRc> {
        self.form.button_clicked()
    }

    /// FormRequestHandler::getAllActions(): the FormAction instances among the fields and actions
    pub fn get_all_actions(&self) -> Vec<FieldRc> {
        self.form.get_all_actions()
    }

    /// FormRequestHandler::checkAccessAction(): a form action (or a field action) is allowed
    pub fn check_access_action(&self, action: &str) -> bool {
        self.get_all_actions().iter().any(|a| a.borrow().as_dyn().downcast_ref::<FormAction>().is_some_and(|a| a.action_name() == action))
    }

    /// FormRequestHandler::getValidationErrorResponse(). `r` renders the form for an ajax request that does not
    /// accept JSON (None = empty body).
    pub fn get_validation_error_response(&self, req: &HttpRequest, session: &mut Session, result: &ValidationResult, r: Option<&Renderer>) -> Response {
        // Check for custom handling mechanism
        if let Some(callback) = self.form.get_validation_response_callback() {
            if let Some(response) = callback(result) {
                return response;
            }
        }
        // Check if handling via ajax
        if req.is_ajax() {
            return self.get_ajax_error_response(req, result, r);
        }
        // Prior to redirection, persist this result in session to re-display on redirect
        self.form.set_session_validation_result(session, result, false);
        self.form.set_session_data(session, self.form.get_data());
        // Determine redirection method
        if self.form.get_redirect_to_form_on_validation_error() {
            return self.redirect_back_to_form(req);
        }
        redirect_back(req)
    }

    /// FormRequestHandler::getAjaxErrorResponse()
    fn get_ajax_error_response(&self, req: &HttpRequest, result: &ValidationResult, r: Option<&Renderer>) -> Response {
        if req.header("accept").is_some_and(|a| a.contains("application/json")) {
            return Response {
                status: 200,
                // no form rendered: the default HTTPCacheControlMiddleware state (the caller adds the ETag)
                headers: vec![("content-type", "application/json".into()), ("cache-control", "no-cache, must-revalidate".into())],
                body: result.get_messages().json_encode(),
            };
        }
        self.form.load_messages_from(result);
        let body = r.map(|r| self.form.for_template(r)).unwrap_or_default();
        Response { status: 200, headers: vec![("content-type", "text/html;charset=UTF-8".into())], body }
    }

    /// FormRequestHandler::redirectBackToForm()
    pub fn redirect_back_to_form(&self, req: &HttpRequest) -> Response {
        let Some(page_url) = get_return_referer(req) else { return redirect_back(req) };
        // Add backURL and anchor
        let page_url = join_links(&[&add_back_url_param(req, &page_url), &format!("#{}", self.form.form_name())]);
        redirect(req, &page_url)
    }
}

/// RequestHandler::httpError() as the Security forms answer it (plain text body); HTTPCacheControlMiddleware
/// disables the cache of an error response
pub fn http_error(status: u16, message: &str) -> Response {
    Response {
        status,
        headers: vec![
            ("content-type", "text/plain;charset=UTF-8".into()),
            ("cache-control", "no-cache, no-store, must-revalidate".into()),
        ],
        body: message.to_string(),
    }
}

/// Controller::redirect() to an absolute URL of this site
pub fn redirect(req: &HttpRequest, url: &str) -> Response {
    Response {
        status: 302,
        headers: vec![("content-type", "text/html; charset=utf-8".into()), ("location", absolute_redirect(&format!("{}://{}", req.scheme(), req.host), url))],
        body: String::new(),
    }
}

/// RequestHandler::getBackURL()
pub fn get_back_url(req: &HttpRequest) -> Option<String> {
    let mut back = req.request_var("BackURL").filter(|u| !u.is_empty());
    if back.is_none() && req.is_ajax() {
        back = req.header("x-backurl").filter(|u| !u.is_empty()).map(str::to_string);
    }
    back.filter(|u| is_site_url(u, &req.host))
}

/// RequestHandler::getReturnReferer()
pub fn get_return_referer(req: &HttpRequest) -> Option<String> {
    req.header("referer").map(str::to_string).filter(|u| !u.is_empty() && is_site_url(u, &req.host))
}

/// RequestHandler::redirectBack(): BackURL, Referer, base URL
pub fn redirect_back(req: &HttpRequest) -> Response {
    let url = get_back_url(req).or_else(|| get_return_referer(req)).unwrap_or_else(|| "/".into());
    redirect(req, &url)
}

/// RequestHandler::addBackURLParam()
pub fn add_back_url_param(req: &HttpRequest, link: &str) -> String {
    match get_back_url(req) {
        Some(b) => join_links(&[link, &format!("?BackURL={}", urlencode(&b))]),
        None => link.to_string(),
    }
}
