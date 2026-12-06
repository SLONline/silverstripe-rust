//! `SilverStripe\Admin\AdminRootController` (admin/code/AdminRootController.php) – the `admin` route: redirects to the
//! default panel and hands the request to the controller whose URL segment matches.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::RwLock;

use framework::control::session::Session;
use framework::control::{join_links, urlencode, Response};
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;
use framework::view::Engine;

use crate::admin_controller::{self, AdminClass, AdminRequest, ADMIN_CONTROLLER};
use crate::cms_menu::{CMSMenu, Sort};
use crate::form_schema_controller::{self, SchemaResult};
use crate::left_and_main::{self, init_requirements, templates_by_class, LeftAndMain, LEFT_AND_MAIN};
use framework::control::pjax_response_negotiator::{respond, Negotiated};
use crate::security_admin::SECURITY_ADMIN;
use crate::template_globals::AdminGlobals;

/// AdminRootController.url_base
pub const URL_BASE: &str = "admin";

/// AdminRootController.default_panel (silverstripe/cms sets CMSMain)
static DEFAULT_PANEL: RwLock<&'static str> = RwLock::new(SECURITY_ADMIN);

/// Sets AdminRootController.default_panel (the class `/admin` redirects to).
pub fn set_default_panel(class: &'static str) {
    *DEFAULT_PANEL.write().unwrap() = class;
}

/// The `Cache-Control` value of CMS responses.
pub const NO_CACHE: &str = "no-cache, no-store, must-revalidate";

/// `SilverStripe\Admin\AdminRootController`: routes `/admin/...` to the admin classes.
pub struct AdminRootController;

impl AdminRootController {
    /// AdminRootController::get_admin_route()
    pub fn get_admin_route() -> &'static str {
        URL_BASE
    }

    /// AdminRootController::admin_url() (base tag enabled: relative to the base URL)
    pub fn admin_url(action: &str) -> String {
        join_links(&[Self::get_admin_route(), action])
    }

    /// AdminRootController::handleRequest(); `rest` are the URL segments after `admin`
    pub fn handle(st: AdminRequest, rest: &[&str], engine: &Engine, session: &mut Session) -> Response {
        let base = st.req.absolute_base_url();
        // the final portion of the request (just /admin): direct to the default panel
        if rest.is_empty() {
            let panel = admin_controller::get(*DEFAULT_PANEL.read().unwrap());
            let segment = panel.and_then(|p| p.url_segment).unwrap_or("");
            let url = join_links(&[&Self::admin_url(""), segment, "/"]);
            return redirect(&format!("{base}/{url}"));
        }
        // the rules: `<url_segment>//<url_rule>` in URL priority order
        for c in CMSMenu::get_cms_classes(Some(ADMIN_CONTROLLER), Sort::UrlPriority) {
            let Some(segment) = c.url_segment.filter(|s| !s.is_empty()) else { continue };
            let parts: Vec<&str> = segment.split('/').collect();
            if rest.len() >= parts.len() && rest[..parts.len()] == parts[..] {
                return handle_controller(c, st, &rest[parts.len()..], engine, session);
            }
        }
        // Fall back to methods defined on LeftAndMain
        handle_controller(&left_and_main::CLASS, st, rest, engine, session)
    }
}

/// Controller::redirect(): 302 (CanonicalURLMiddleware adds `Vary: X-Forwarded-Protocol`)
fn redirect(location: &str) -> Response {
    let headers: Vec<(&'static str, String)> = vec![
        ("content-type", "text/html; charset=utf-8".into()),
        ("location", location.to_string()),
        ("vary", "X-Forwarded-Protocol".into()),
        ("cache-control", NO_CACHE.into()),
    ];
    Response { status: 302, headers, body: String::new() }
}

/// AdminController::redirect(): an ajax request gets the headers of the controller response (`extra`, then
/// `X-Pjax` of the request) and an empty 200 response the client re-requests; otherwise Controller::redirect()
/// to the absolute URL of `url` (relative to the base URL)
pub fn admin_redirect(lam: &LeftAndMain, url: &str, extra: Vec<(&'static str, String)>) -> Response {
    let st = &lam.st;
    if st.is_ajax() {
        let mut headers: Vec<(&'static str, String)> = vec![("content-type", "text/html; charset=utf-8".into())];
        headers.extend(extra);
        // the X-Pjax of the request (an action may have replaced it: `$request->addHeader('X-Pjax', 'Content')`)
        if let Some(pjax) = st.header("x-pjax").filter(|_| !headers.iter().any(|(k, _)| *k == "x-pjax")) {
            headers.push(("x-pjax", pjax.to_string()));
        }
        headers.push(("cache-control", NO_CACHE.into()));
        return Response { status: 200, headers, body: String::new() };
    }
    redirect(&framework::control::absolute_url(&st.req.absolute_base_url(), url))
}

/// marks a response as an uncaught exception (see `exception_response`)
const EXCEPTION_HEADER: &str = "x-ss-exception";

/// an uncaught exception / PHP error (InvalidArgumentException, Error): the friendly 500 page of the
/// HTTPOutputHandler, without the LeftAndMain headers. Outside ajax requests ErrorPageErrorFormatter
/// shows the static `assets/error-500.html` when it exists.
pub fn exception_response(st: &AdminRequest) -> Response {
    let static_page = (!st.is_ajax())
        .then(|| std::fs::read_to_string(st.store.base_path.join("public/assets/error-500.html")).ok())
        .flatten();
    // HTTPOutputHandler sets `text/html;charset=utf-8` (no space)
    let mut res = html_response(500, static_page.unwrap_or_else(|| "There has been an error".to_string()));
    // the error handler sends no middleware headers (no `Vary`, no `Cache-Control`)
    res.headers = vec![("content-type", "text/html;charset=utf-8".into()), (EXCEPTION_HEADER, String::new())];
    res
}

/// RequestHandler::httpError() outside of LeftAndMain: plain text response
pub fn plain_error(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: vec![
            ("content-type", "text/plain;charset=UTF-8".into()),
            ("vary", "X-Forwarded-Protocol".into()),
            ("cache-control", NO_CACHE.into()),
        ],
        body: body.to_string(),
    }
}

/// The variable names of a `url_rule` such as `/$Action/$ID/$OtherID`
fn rule_vars(rule: &str) -> Vec<&str> {
    rule.split('/').filter_map(|p| p.strip_prefix('$')).collect()
}

/// HTTPResponse status descriptions used by the CMS error page
fn status_description(code: u16) -> &'static str {
    match code {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "",
    }
}

/// `$controller->handleRequest($request)` for one admin controller with the URL parameters
/// left after its URL segment
fn handle_controller(class: &'static AdminClass, st: AdminRequest, params: &[&str], engine: &Engine, session: &mut Session) -> Response {
    let is_lam = class.is_a(LEFT_AND_MAIN);
    let st = Rc::new(st);
    // the request's records for the named shortcode parsers (HTMLEditorField::setValue(): `regenerator`)
    let _current_store = framework::view::parsers::shortcode_parser::CurrentStore::enter(&st.store);
    let lam = LeftAndMain::new(class, st.clone());
    *lam.edit_form_session_result.borrow_mut() = session.get("FormInfo.Form_EditForm.result").filter(|v| !v.is_null()).cloned();
    *lam.import_form_session_result.borrow_mut() = session.get("FormInfo.Form_ImportForm.result").filter(|v| !v.is_null()).cloned();

    // AdminController::init(): permission check
    if !class.can_view(st.member.as_deref()) {
        let mut res = permission_failure(&lam, is_lam, engine, session);
        // ModelAdmin::init() goes on after parent::init(): an unknown model tab without a redirection (the ajax
        // fake redirect sets no Location) is an uncaught RuntimeException; the error response keeps the headers
        // the controller's response had (X-Reauthenticate, the fake redirect's X-ControllerURL / X-Pjax)
        if class.is_a(crate::model_admin::MODEL_ADMIN)
            && res.header("location").is_none()
            && crate::model_admin::init_model_tab(&lam, params.first().copied().filter(|p| !p.is_empty())).is_err()
        {
            let mut err = exception_response(&st);
            err.headers.retain(|(k, _)| *k != EXCEPTION_HEADER);
            if st.is_ajax() && st.member.is_some() {
                if let Some(url) = other_section(&lam, engine) {
                    err.headers.push(("x-controllerurl", url));
                    if let Some(p) = st.header("x-pjax").filter(|p| !p.is_empty()) {
                        err.headers.push(("x-pjax", p.to_string()));
                    }
                }
            }
            if let Some(v) = res.header("x-reauthenticate") {
                err.headers.push(("x-reauthenticate", v.to_string()));
            }
            return err;
        }
        if is_lam {
            // AdminController::init() returns, but the subclasses' init() goes on after parent::init()
            // (LeftAndMain's own requirements come with onInit, which is not reached); HTTPResponse::output()
            // includes them for an ajax request
            if st.is_ajax() {
                let mut globals = AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
                globals.security_id = st.security_id.clone();
                // the DataStore that DataLists of the templates query ($List)
                let _store = st.store.enter();
                let r = Renderer::new(engine, &st.req, &globals);
                for c in class.ancestry() {
                    if std::ptr::eq(c, &crate::admin_controller::ADMIN_CLASS) {
                        continue;
                    }
                    if let Some(init) = c.init {
                        init(&st, engine, &mut r.requirements.borrow_mut());
                    }
                }
                res.headers.extend(r.requirements.borrow_mut().include_in_response());
            }
            add_lam_headers(&lam, engine, &mut res);
        }
        return res;
    }

    // RequestHandler::handleRequest(): the class's url_handlers come before its url_rule
    for c in class.ancestry().iter().rev() {
        if let Some(f) = c.url_handler {
            if let Some(res) = f(&lam, params, engine) {
                return res;
            }
        }
    }

    // a class's own url_handlers rule (AssetAdminOpen `GET api/read/$ID!` => apiRead)
    let handler_action = if is_lam { class.match_url_handler(&st.http.method, params).filter(|a| class.allows_action(a)) } else { None };
    let vars = rule_vars(class.url_rule);
    // a class's own `show/...` URL handler (ReportAdmin `show/$ReportClass/$Action`) takes the rest
    let show_handler = params.first().is_some_and(|p| p.eq_ignore_ascii_case("show")) && class.ancestry().iter().any(|c| c.show_handler);
    // the rest of the URL is only handled by a request handler that an action returns (a Form: field/…)
    let sub_url = params.len() > vars.len();
    // the URL's action (`$Action`; ModelAdmin: `$ModelClass/$Action`)
    let url_action = vars.iter().position(|v| *v == "Action").and_then(|i| params.get(i).copied()).or_else(|| params.first().copied()).unwrap_or("");
    // RequestHandler::handleAction(): a controller (not LeftAndMain) checks the action before the rest of the URL
    if sub_url && !is_lam && !show_handler && !url_action.is_empty() && !class.allows_action(url_action) {
        return plain_error(404, &format!("Action '{url_action}' isn't available on this handler."));
    }
    if sub_url && !show_handler && handler_action.is_none() && !(is_lam && class.allows_action(url_action)) {
        return plain_error(404, "I can't handle sub-URLs on this handler.");
    }
    let param = |name: &str| vars.iter().position(|v| *v == name).and_then(|i| params.get(i).copied()).filter(|p| !p.is_empty());
    // ModelAdmin::init(): the model tab (an unknown one is a RuntimeException)
    if class.is_a(crate::model_admin::MODEL_ADMIN) && crate::model_admin::init_model_tab(&lam, param("ModelClass")).is_err() {
        // the uncaught exception after parent::init(): the error page; an ajax response carries the
        // requirements LeftAndMain::init() added (HTTPResponse::output())
        let mut res = exception_response(&st);
        res.headers.retain(|(k, _)| *k != EXCEPTION_HEADER);
        if st.is_ajax() {
            let globals = AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
            // the DataStore that DataLists of the templates query ($List)
            let _store = st.store.enter();
            let r = Renderer::new(engine, &st.req, &globals);
            init_requirements(lam.class, &st, engine, &mut r.requirements.borrow_mut());
            res.headers.extend(r.requirements.borrow_mut().include_in_response());
        }
        return res;
    }
    let action = handler_action.or(param("Action")).unwrap_or("index");
    *lam.action.borrow_mut() = action.to_string();
    *lam.url_params.borrow_mut() = vars.iter().zip(params.iter()).map(|(k, v)| (k.to_string(), v.to_string())).collect();

    if !is_lam {
        // an allowed action the class implements (SudoModeController::activate())
        if !action.eq_ignore_ascii_case("index") && class.allows_action(action) {
            let globals = AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
            // the DataStore that DataLists of the templates query ($List)
            let _store = st.store.enter();
            let r = Renderer::new(engine, &st.req, &globals);
            for c in class.ancestry().iter().rev() {
                if let Some(f) = c.action {
                    if let Some(res) = f(&lam, action, params, &r) {
                        for (k, v) in lam.session_writes.borrow_mut().drain(..) {
                            session.set(&k, v);
                        }
                        for k in lam.session_clears.borrow_mut().drain(..) {
                            session.clear(&k);
                        }
                        return res;
                    }
                }
            }
        }
        return match action.to_ascii_lowercase().as_str() {
            "index" => controller_page(&lam, engine),
            _ if class.allows_action(action) => plain_error(500, ""),
            _ => plain_error(404, &format!("Action '{action}' isn't available on this handler.")),
        };
    }

    let mut globals = AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
    globals.security_id = st.security_id.clone();
    // the DataStore that DataLists of the templates query ($List)
    let _store = st.store.enter();
    let r = Renderer::new(engine, &st.req, &globals);
    // LeftAndMain::init()
    init_requirements(lam.class, &st, engine, &mut r.requirements.borrow_mut());
    // a class's own `show` handling first (ReportAdmin::handleAction() checks the report)
    let mut show_override = None;
    if action.eq_ignore_ascii_case("show") {
        for c in class.ancestry().iter().rev() {
            if let Some(f) = c.action {
                show_override = f(&lam, action, params, &r);
                if show_override.is_some() {
                    break;
                }
            }
        }
    }
    // FormRequestHandler of a record EditForm for the rest of the URL (`$Action//$ID/$OtherID`; CMSMain's
    // `EditForm/$ID` takes the ID first): `GET schema` => getSchema, other URLs are not handled (`field/…` is)
    let mut edit_form_handled = if show_override.is_none() && handler_action.is_none() { edit_form_request_handler(&lam, &st, action, params, &vars, &r) } else { None };
    if edit_form_handled.as_ref().is_some_and(|res| res.status == 404 && res.body == SUB_URLS_ERROR) {
        return edit_form_handled.unwrap();
    }
    // a Form's httpSubmission() (the form's URL as the action)
    let mut submitted = None;
    if !sub_url && show_override.is_none() && handler_action.is_none() && edit_form_handled.is_none() {
        for c in class.ancestry().iter().rev() {
            if let Some(f) = c.form_submit {
                submitted = f(&lam, action, params, &r, session);
                if submitted.is_some() {
                    break;
                }
            }
        }
    }
    let mut res = match action.to_ascii_lowercase().as_str() {
        _ if handler_action.is_some() => {
            let mut handled = None;
            for c in class.ancestry().iter().rev() {
                if let Some(f) = c.action {
                    handled = f(&lam, action, params, &r);
                    if handled.is_some() {
                        break;
                    }
                }
            }
            handled.unwrap_or_else(|| plain_error(500, ""))
        }
        _ if show_override.is_some() => show_override.take().unwrap(),
        _ if edit_form_handled.is_some() => edit_form_handled.take().unwrap(),
        _ if submitted.is_some() => submitted.take().unwrap(),
        // a Form's request handler (FormRequestHandler::handleField() …) for the rest of the URL
        // (FormSchemaController's `GET schema/$FormName/$ItemID/$OtherItemID` takes up to four parts)
        _ if sub_url && !(action.eq_ignore_ascii_case("schema") && params.len() <= 4) => {
            let mut handled = None;
            for c in class.ancestry().iter().rev() {
                if let Some(f) = c.sub_url_handler {
                    handled = f(&lam, action, params, &r, session);
                    if handled.is_some() {
                        break;
                    }
                }
            }
            for c in class.ancestry().iter().rev() {
                if handled.is_some() {
                    break;
                }
                if let Some(f) = c.action {
                    handled = f(&lam, action, params, &r);
                    if handled.is_some() {
                        break;
                    }
                }
            }
            match handled {
                // a nested request handler without a matching rule (FormRequestHandler::handleField() of an
                // unknown field): the error leaves before LeftAndMain adds its headers
                Some(res) if res.status == 404 && res.body == SUB_URLS_ERROR => return res,
                Some(res) => res,
                // RequestHandler::handleRequest(): the error leaves before LeftAndMain adds its headers
                None => {
                    let mut res = plain_error(404, SUB_URLS_ERROR);
                    if st.is_ajax() {
                        res.headers.extend(r.requirements.borrow_mut().include_in_response());
                    }
                    return res;
                }
            }
        }
        "index" | "addform" => negotiate(&lam, &r),
        "show" => {
            if let Some(id) = param("ID") {
                lam.record_id.set(Some(id.parse::<i64>().unwrap_or(0)));
            }
            negotiate(&lam, &r)
        }
        // EditForm/field/$FieldName (the rule's parameters took the rest of the URL): the class's form request
        // handler (FormRequestHandler::handleField())
        "editform" if params.get(1).is_some_and(|p| p.eq_ignore_ascii_case("field")) => {
            let mut handled = None;
            for c in class.ancestry().iter().rev() {
                if let Some(f) = c.action {
                    handled = f(&lam, action, params, &r);
                    if handled.is_some() {
                        break;
                    }
                }
            }
            handled.unwrap_or_else(|| error_page(&lam, &r, 405, ""))
        }
        // Form::httpSubmission() of a GET request
        "editform" | "batchactionsform" => error_page(&lam, &r, 405, ""),
        "schema" => {
            let form_name = params.get(1).copied();
            let url = st.req.url.clone();
            let header = st.header("x-formschema-request");
            match form_schema_controller::schema(class, form_name, &url, header, left_and_main::has_form) {
                // a form the class builds itself: getSchemaResponse($schemaID, $this->{$formMethod}($itemID))
                SchemaResult::Ok(_) if form_name.is_some_and(|f| class.ancestry().iter().any(|c| c.form_methods.iter().any(|m| m.eq_ignore_ascii_case(f)))) => {
                    let hook = class.ancestry().iter().rev().find_map(|c| c.schema_form);
                    let item_id = params.get(2).copied().filter(|p| !p.is_empty());
                    match hook.map(|h| h(&lam, form_name.unwrap_or(""), item_id, &r)) {
                        Some(Ok(form)) => form_schema_controller::schema_response(&url, header, &form),
                        Some(Err(res)) => res,
                        None => exception_response(&st),
                    }
                }
                // getEditForm($itemID) of a class building its record form: getSchemaResponse($schemaID, $form)
                SchemaResult::Ok(_) if form_name.is_some_and(|f| f.eq_ignore_ascii_case("EditForm")) && class.ancestry().iter().any(|c| c.record_edit_form.is_some()) => {
                    if let Some(id) = params.get(2).and_then(|p| p.parse::<i64>().ok()) {
                        lam.record_id.set(Some(id));
                    }
                    let form = lam.get_record_edit_form(&r).unwrap_or_else(|| lam.empty_framework_form(&r));
                    // CMSMain::getEditForm($id): `HiddenField::create('ID', false, $id)` of the URL's (string) ItemID
                    if let Some(item_id) = params.get(2).filter(|p| p.parse::<i64>().is_ok()) {
                        // (CMSPageHistoryViewerController replaces the fields: `HiddenField::create('ID', null, $record->ID)`)
                        let ancestry = class.ancestry();
                        if ancestry.iter().any(|c| c.class == "SilverStripe\\CMS\\Controllers\\CMSMain")
                            && !ancestry.iter().any(|c| c.class == "SilverStripe\\VersionedAdmin\\Controllers\\CMSPageHistoryViewerController")
                        {
                            if let Some(field) = form.fields().data_field_by_name("ID") {
                                field.borrow_mut().set_value(framework::php_serialize::PhpValue::str(*item_id));
                            }
                        }
                    }
                    let parts: Vec<&str> = header.unwrap_or("").split(',').map(str::trim).collect();
                    match framework::forms::schema::form_schema::FormSchema::get_multipart_schema(&parts, &url, Some(&form), None) {
                        Ok(data) => json_response(200, data.json_encode()),
                        Err(_) => exception_response(&st),
                    }
                }
                SchemaResult::Ok(body) => json_response(200, body),
                SchemaResult::Error(code, msg) => json_response(code, admin_controller::json_error_body(code, msg)),
            }
        }
        _ if class.allows_action(action) => {
            let mut handled = None;
            for c in class.ancestry().iter().rev() {
                if let Some(f) = c.action {
                    handled = f(&lam, action, params, &r);
                    if handled.is_some() {
                        break;
                    }
                }
            }
            handled.unwrap_or_else(|| match action.to_ascii_lowercase().as_str() {
                // LeftAndMain::printable(): getEditForm() always gives a form, then
                // `$form->setActions(null)` is a TypeError (setActions(FieldList $actions))
                "printable" => exception_response(&lam.st),
                _ => plain_error(500, ""),
            })
        }
        // RequestHandler::handleAction(): httpError(404) – the plain message for ajax requests
        _ => error_response_with_message(&lam, &r, 404, &format!("Action '{action}' isn't available on this handler.")),
    };
    // HTTPResponse::output(): Requirements::include_in_response() for ajax requests
    if st.is_ajax() {
        res.headers.extend(r.requirements.borrow_mut().include_in_response());
    }
    // an uncaught exception leaves before LeftAndMain adds its headers
    if res.header(EXCEPTION_HEADER).is_some() {
        res.headers.retain(|(k, _)| *k != EXCEPTION_HEADER);
        return res;
    }
    add_lam_headers(&lam, engine, &mut res);
    // GridField_FormAction states (FormAction\SessionStore::save())
    for (k, v) in lam.session_writes.borrow_mut().drain(..) {
        session.set(&k, v);
    }
    for k in lam.session_clears.borrow_mut().drain(..) {
        session.clear(&k);
    }
    res
}

/// A JSON response with the given status and body.
pub fn json_response(status: u16, body: String) -> Response {
    Response {
        status,
        headers: vec![("content-type", "application/json".into()), ("vary", "X-Forwarded-Protocol".into()), ("cache-control", NO_CACHE.into())],
        body,
    }
}

/// RequestHandler::handleRequest() without a matching rule
pub const SUB_URLS_ERROR: &str = "I can't handle sub-URLs on this handler.";

/// LeftAndMain::handleRequest(): X-Controller, X-Title, X-Frame-Options, Vary
/// The FormRequestHandler of a record EditForm (a class with `record_edit_form`) for the URL parts after the form:
/// RequestHandler with `$Action//$ID/$OtherID` (CMSMain: `EditForm/$ID`, its ID first). None leaves the URL to the
/// form's own handling (no parts left, `field/…`).
fn edit_form_request_handler(lam: &Rc<LeftAndMain>, st: &AdminRequest, action: &str, params: &[&str], vars: &[&str], r: &Renderer) -> Option<Response> {
    let class = lam.class;
    if !action.eq_ignore_ascii_case("EditForm") || !class.ancestry().iter().any(|c| c.record_edit_form.is_some()) {
        return None;
    }
    let action_at = vars.iter().position(|v| *v == "Action").unwrap_or(0);
    let id_param = class.ancestry().iter().any(|c| c.class == "SilverStripe\\CMS\\Controllers\\CMSMain");
    let rest = params.get(action_at + 1 + usize::from(id_param)..).unwrap_or(&[]);
    // CMSMain::EditForm(): getEditForm() of an ID that is not numeric fails
    let id = params.get(action_at + 1).copied();
    if id_param && id.is_some_and(|id| !id.is_empty() && id != "root" && id.parse::<i64>().is_err()) {
        return Some(exception_response(st));
    }
    if rest.is_empty() || rest[0].eq_ignore_ascii_case("field") {
        return None;
    }
    if let Some(id) = id.filter(|_| id_param).and_then(|id| id.parse::<i64>().ok()) {
        lam.record_id.set(Some(id));
    }
    let is_get = st.http.method.eq_ignore_ascii_case("GET");
    if !is_get || rest[0] != "schema" {
        return Some(error_page(lam, r, 404, ""));
    }
    if rest.len() > 1 {
        return Some(plain_error(404, SUB_URLS_ERROR));
    }
    let form = lam.get_record_edit_form(r).unwrap_or_else(|| lam.empty_framework_form(r));
    // FormRequestHandler::getSchema(): FormSchema::getMultipartSchema() of the header, `$request->getURL()` as the ID
    let header = st.header(framework::forms::schema::form_schema::SCHEMA_HEADER).unwrap_or("");
    let parts: Vec<&str> = header.split(',').map(str::trim).collect();
    Some(match framework::forms::schema::form_schema::FormSchema::get_multipart_schema(&parts, &st.req.url, Some(&form), None) {
        Ok(data) => json_response(200, data.json_encode()),
        Err(_) => exception_response(st),
    })
}

fn add_lam_headers(lam: &Rc<LeftAndMain>, engine: &Engine, res: &mut Response) {
    if res.header("x-controller").is_none() {
        res.headers.push(("x-controller", lam.class.class.to_string()));
    }
    if res.header("x-title").is_none() {
        res.headers.push(("x-title", urlencode(&lam.title(engine))));
    }
    res.headers.push(("x-frame-options", left_and_main::frame_options().into()));
    // addHeader() replaces the Vary header
    res.headers.retain(|h| h.0 != "vary");
    res.headers.push(("vary", "X-Requested-With".into()));
}

/// LeftAndMain::onInitPermissionFailure(): the URL of the first other section the member can see
fn other_section(lam: &Rc<LeftAndMain>, engine: &Engine) -> Option<String> {
    let st = &lam.st;
    st.member.as_ref()?;
    let own = lam.link("");
    CMSMenu::get_viewable_menu_items(st.member.as_deref(), engine).into_iter().map(|(_, item)| item).find_map(|item| {
        (!item.url.is_empty() && item.url != own && item.controller.and_then(admin_controller::get).is_some_and(|c| c.can_view(st.member.as_deref())))
            .then(|| item.url.clone())
    })
}

/// AdminController::init() permission failure: onInitPermissionFailure() then
/// Security::permissionFailure()
pub fn permission_failure(lam: &Rc<LeftAndMain>, is_lam: bool, engine: &Engine, session: &mut Session) -> Response {
    let st = &lam.st;
    let base = st.req.absolute_base_url();
    let mut fake_redirect_pjax: Option<String> = None;
    if is_lam {
        // LeftAndMain::onInitPermissionFailure(): the first other section the member can see
        let own = lam.link("");
        for item in CMSMenu::get_viewable_menu_items(st.member.as_deref(), engine) {
            let (_, item) = item;
            if st.member.is_none() {
                break;
            }
            if !item.url.is_empty()
                && item.url != own
                && item.controller.and_then(admin_controller::get).is_some_and(|c| c.can_view(st.member.as_deref()))
            {
                // AdminController::redirect(): an ajax request gets a fake redirect (X-ControllerURL, X-Pjax) and
                // init() goes on to the permission failure
                if st.is_ajax() {
                    fake_redirect_pjax = st.header("x-pjax").filter(|p| !p.is_empty()).map(str::to_string);
                    break;
                }
                return redirect(&format!("{base}/{}", item.url));
            }
        }
    }
    if st.member.is_some() {
        session.clear("BackURL");
        // Security::permissionFailure() for a logged-in member renders the login form with 403 (an ajax
        // request gets the error text; the X-Pjax header of the fake redirect stays)
        if st.is_ajax() {
            let mut res = html_response(403, "There has been an error".to_string());
            if let Some(p) = fake_redirect_pjax {
                res.headers.push(("x-pjax", p));
            }
            return res;
        }
        return plain_error(403, "");
    }
    // Security::permissionFailure(): an ajax request without a member gets 403 "Not logged in" and may
    // re-authenticate (CMSSecurity)
    if st.is_ajax() {
        let text = engine.translate("SilverStripe\\CMS\\Controllers\\ContentController.NOTLOGGEDIN", "Not logged in");
        let mut res = Response { status: 403, headers: vec![("content-type", "text/html; charset=utf-8".into())], body: text.clone() };
        res.headers.push((framework::control::REASON_PHRASE_HEADER, text));
        res.headers.push(("x-reauthenticate", "1".into()));
        return res;
    }
    // Security::permissionFailure(): message and BackURL in the session, redirect to the login form
    let message = engine.translate(&format!("{ADMIN_CONTROLLER}.PERMDEFAULT"), "You must be logged in to access the administration area.");
    session.set("Security.Message.message", PhpValue::str(message));
    session.set("Security.Message.type", PhpValue::str("warning"));
    session.set("Security.Message.cast", PhpValue::str("text"));
    let back = format!("/{}", st.req.url_with_query());
    session.set("BackURL", PhpValue::str(back.clone()));
    redirect(&format!("{base}/Security/login?BackURL={}", urlencode(&back)))
}

/// `renderWith($this->getViewer('show'))` with the CMS requirements (init() already ran)
pub fn render_main(lam: &Rc<LeftAndMain>, r: &Renderer, overlay: HashMap<String, Value>) -> String {
    // Controller::getViewer(): `<Class>_<action>`, `<Class>` up the ancestry
    let mut cands = vec![];
    for c in lam.class.ancestry().iter().rev() {
        cands.push((format!("{}_show", c.class), None));
        cands.push((c.class.to_string(), None));
    }
    cands.push(("SilverStripe\\Control\\Controller".to_string(), None));
    let Some(tpl) = r.engine.find_template_typed(&cands, None) else { return String::new() };
    let out = r.render_template(&tpl, lam.value(), overlay);
    // SSViewer rewriteHashLinks is disabled in the CMS
    r.requirements.borrow_mut().include_in_html(out)
}

/// (CanonicalURLMiddleware adds `Vary: X-Forwarded-Protocol`, LeftAndMain replaces it)
pub fn html_response(status: u16, body: String) -> Response {
    Response {
        status,
        headers: vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("vary", "X-Forwarded-Protocol".into()),
            ("cache-control", NO_CACHE.into()),
        ],
        body,
    }
}

/// LeftAndMain::index() / show(): `$this->getResponseNegotiator()->respond($request)`
pub fn negotiate(lam: &Rc<LeftAndMain>, r: &Renderer) -> Response {
    let st = &lam.st;
    match respond(st.header("x-pjax"), st.is_ajax(), true, |f| lam.pjax_fragment(f, r)) {
        Negotiated::Default => html_response(200, render_main(lam, r, HashMap::new())),
        Negotiated::Json(body) => json_response(200, body),
        Negotiated::Error(code, msg) => error_response(lam, r, code, &msg),
    }
}

/// An HTTPResponse_Exception thrown in an action: LeftAndMain::afterHandleRequest() turns it into
/// the CMS error page unless the request is ajax
pub fn error_response(lam: &Rc<LeftAndMain>, r: &Renderer, code: u16, msg: &str) -> Response {
    if lam.st.is_ajax() {
        // httpError() without a message: the friendly error of the HTTPOutputHandler
        return plain_error(code, if msg.is_empty() { "There has been an error" } else { msg });
    }
    error_page(lam, r, code, "")
}

/// httpError($code, $message): the plain message for ajax requests, else the CMS error page (which shows
/// the message)
pub fn error_response_with_message(lam: &Rc<LeftAndMain>, r: &Renderer, code: u16, msg: &str) -> Response {
    if lam.st.is_ajax() {
        return plain_error(code, msg);
    }
    error_page(lam, r, code, msg)
}

/// SecurityToken::checkRequest(): the `X-SecurityID` header or the `SecurityID` request var
pub fn check_security_token(st: &AdminRequest) -> bool {
    let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
    !st.security_id.is_empty() && token.as_deref() == Some(st.security_id.as_str())
}

/// GridField::index() → gridFieldAlterAction() without an alter action: the form's CSRF check (400), then
/// the field holder for `X-Pjax: CurrentField`, else the form (forTemplate())
pub fn grid_field_index(lam: &Rc<LeftAndMain>, r: &Renderer, field_holder: impl FnOnce() -> String, form: impl FnOnce() -> String) -> Response {
    if !check_security_token(&lam.st) {
        let message = r.engine.t(
            "SilverStripe\\Forms\\Form.CSRF_FAILED_MESSAGE",
            "There seems to have been a technical problem. Please click the back button, refresh your browser, and try again.",
            &[],
        );
        return error_response(lam, r, 400, &message);
    }
    let body = if lam.st.header("x-pjax") == Some("CurrentField") { field_holder() } else { form() };
    html_response(200, body)
}

/// The rest of a field URL after `field/$FieldName`: GridField::index() (nothing, `index` or
/// `gridFieldAlterAction`)
pub fn is_grid_field_index(rest: &[&str]) -> bool {
    match rest {
        [] => true,
        [a] => a.eq_ignore_ascii_case("index") || a.eq_ignore_ascii_case("gridFieldAlterAction"),
        _ => false,
    }
}

/// LeftAndMain::afterHandleRequest() for an error response: the CMS page with the error message
pub fn error_page(lam: &Rc<LeftAndMain>, r: &Renderer, code: u16, message: &str) -> Response {
    *lam.http_error_message.borrow_mut() = message.to_string();
    let error_type = status_description(code);
    let engine = r.engine;
    let default_message = engine.t(&format!("{LEFT_AND_MAIN}.ErrorMessage"), "Sorry, it seems there was a {errorcode} error.", &[("errorcode", code.to_string())]);
    let msg = engine.translate(&format!("{LEFT_AND_MAIN}.ErrorMessage{code}"), &default_message);
    let mut inner = HashMap::new();
    inner.insert("errorcode".to_string(), Value::Int(code as i64));
    inner.insert("errortype".to_string(), Value::text(error_type));
    inner.insert("message".to_string(), Value::html(msg));
    let content = lam.render_with(&lam.get_templates_with_suffix("_Error"), r, inner).unwrap_or_default();
    let mut overlay = HashMap::new();
    overlay.insert("title".to_string(), Value::text(format!("{} - {error_type}", left_and_main::application_name())));
    overlay.insert("content".to_string(), Value::html(content));
    // init() runs again before the error page is rendered
    init_requirements(lam.class, &lam.st, engine, &mut r.requirements.borrow_mut());
    html_response(code, render_main(lam, r, overlay))
}

/// Controller::index() of an AdminController that is not a LeftAndMain: the framework's
/// default `Controller.ss` page
fn controller_page(lam: &Rc<LeftAndMain>, engine: &Engine) -> Response {
    let st = &lam.st;
    let mut globals = AdminGlobals::new(Value::Null, &st.store, st.member.clone(), &st.env_type);
    globals.security_id = st.security_id.clone();
    // the DataStore that DataLists of the templates query ($List)
    let _store = st.store.enter();
    let r = Renderer::new(engine, &st.req, &globals);
    let mut cands: Vec<(String, Option<&'static str>)> = vec![];
    for c in lam.class.ancestry().iter().rev() {
        cands.push((c.class.to_string(), None));
    }
    cands.push(("SilverStripe\\Control\\Controller".to_string(), None));
    let body = match engine.find_template_typed(&cands, None) {
        Some(tpl) => {
            let out = r.render_template(&tpl, Value::Null, HashMap::new());
            r.requirements.borrow_mut().include_in_html(out)
        }
        None => String::new(),
    };
    html_response(200, body)
}

/// templates_by_class re-export for other crates
pub fn templates(class: &'static AdminClass, suffix: &str) -> Vec<(String, Option<&'static str>)> {
    templates_by_class(class, suffix, LEFT_AND_MAIN)
}
