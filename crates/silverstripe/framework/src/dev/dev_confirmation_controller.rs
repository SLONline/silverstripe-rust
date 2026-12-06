//! SilverStripe\Dev\DevConfirmationController – the confirmation handler of `dev/confirm/$StorageID`
//! (Confirmation\Handler with the DebugView header and info)

use std::rc::Rc;

use super::dev_request::{DevRequest, DevResult};
use super::development_admin::DEVELOPMENT_ADMIN_CLASS;
use crate::array_data::ArrayData;
use crate::control::Response;
use crate::forms::form::{FormView, SecurityToken};
use crate::forms::form_request_handler::{self as frh, FormRequestHandler};
use crate::forms::validation::ValidationResult;
use crate::security::confirmation::form::Form;
use crate::security::confirmation::handler::Handler;
use crate::security::confirmation::storage::Storage;
use crate::security::security_token;
use crate::view::value::Value;

/// The PHP class name
pub const DEV_CONFIRMATION_CONTROLLER_CLASS: &str = "SilverStripe\\Dev\\DevConfirmationController";

/// `DevConfirmationController`: the `dev/confirm` controller
pub struct DevConfirmationController;

impl DevConfirmationController {
    /// url_handlers `$StorageID!/$Action//$ID/$OtherID` => `$Action` (index, Form)
    pub fn handle(&self, ctx: &mut DevRequest, rest: &str) -> DevResult {
        let mut parts = rest.split('/').filter(|p| !p.is_empty());
        let Some(storage_id) = parts.next().map(crate::control::urldecode) else {
            return DevResult::NotFound;
        };
        let handler = Handler { request_url: ctx.url(), storage_id };
        match parts.next().unwrap_or("index") {
            "index" => self.index(ctx, &handler),
            a if a.eq_ignore_ascii_case("Form") => self.form_submission(ctx, &handler),
            _ => DevResult::NotFound,
        }
    }

    /// Handler::Form(): the form of the storage, its actions handled by FormRequestHandler
    fn form(&self, ctx: &mut DevRequest, handler: &Handler) -> Result<Form, Response> {
        if handler.storage_id.trim().is_empty() {
            return Err(frh::http_error(404, "Undefined StorageID"));
        }
        let token = SecurityToken { name: "SecurityID".into(), value: security_token(ctx.session) };
        let req = ctx.req;
        let mut storage = Storage::new(ctx.session, &handler.storage_id, false);
        let form = Form::new(&mut storage, "Form", &ctx.engine.i18n, token, |k| req.cookie(k)).map_err(|e| frh::http_error(400, &e.0))?;
        // the controller is the handler: Handler::Link() with VersionedStateExtension::updateLink()
        form.form.set_controller_link(Some(&ctx.update_link(handler.link(None))));
        Ok(form)
    }

    /// DevConfirmationController::index(): the DebugView header and info, then Handler::index() rendered
    /// by DevelopmentAdmin (Controller::handleAction() customises it with the action's array)
    fn index(&self, ctx: &mut DevRequest, handler: &Handler) -> DevResult {
        let form = match self.form(ctx, handler) {
            Ok(f) => f,
            Err(r) => return DevResult::Response(r),
        };
        let renderer = ctx.debug_view();
        let t = &ctx.engine.i18n;
        let mut body = renderer.render_header();
        body.push_str(&renderer.render_info(
            &t.t(&format!("{DEV_CONFIRMATION_CONTROLLER_CLASS}.INFO_TITLE"), "Security Confirmation", &[]),
            &ctx.absolute_base_url(),
            Some(&t.t(&format!("{DEV_CONFIRMATION_CONTROLLER_CLASS}.INFO_DESCRIPTION"), "Confirm potentially dangerous operation", &[])),
        ));
        let data = ArrayData::new([("Title", Value::text(Handler::form_title(t))), ("Form", Value::Obj(Rc::new(FormView(form.form.clone()))))]);
        body.push_str(&ctx.render_with(DEVELOPMENT_ADMIN_CLASS, data.value()));
        form.form.clear_form_state(ctx.session);
        DevResult::Response(Response {
            status: 200,
            headers: vec![
                ("content-type", "text/html; charset=utf-8".into()),
                ("vary", "X-Forwarded-Protocol".into()),
                // Form::forTemplate(): HTTPCacheControlMiddleware::disableCache(true)
                ("cache-control", "no-cache, no-store, must-revalidate".into()),
            ],
            body,
        })
    }

    /// `Form` action: FormRequestHandler::httpSubmission() → Form::doConfirm() / doRefuse()
    fn form_submission(&self, ctx: &mut DevRequest, handler: &Handler) -> DevResult {
        let form = match self.form(ctx, handler) {
            Ok(f) => f,
            Err(r) => return DevResult::Response(r),
        };
        let frh_handler = FormRequestHandler::new(form.form.clone());
        let submission = match frh_handler.http_submission(ctx.req, ctx.session, &ctx.engine.i18n, None) {
            Ok(s) => s,
            Err(r) => return DevResult::Response(r),
        };
        let mut storage = Storage::new(ctx.session, &handler.storage_id, false);
        let res = match submission.func_name.as_deref() {
            Some("doRefuse") => frh::redirect(ctx.req, &Form::do_refuse(&mut storage)),
            Some("doConfirm") => match Form::do_confirm(&mut storage, &form.form.get_data()) {
                Ok(url) => frh::redirect(ctx.req, &url),
                Err(e) => {
                    drop(storage);
                    let mut result = ValidationResult::new();
                    result.add_error(&e.0, "error");
                    form.form.load_messages_from(&result);
                    frh_handler.get_validation_error_response(ctx.req, ctx.session, &result, None)
                }
            },
            _ => frh::http_error(404, "Could not find a suitable form-action callback function"),
        };
        DevResult::Response(res)
    }
}
