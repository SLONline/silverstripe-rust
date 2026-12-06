//! `SilverStripe\SessionManager\Controllers\LoginSessionController`: Director rule `loginsession//$ID`;
//! `DELETE $ID` (and the `remove` action) revokes a login session of the current member (JSON responses).

use std::collections::HashMap;
use std::rc::Rc;

use framework::control::request::HttpRequest;
use framework::control::{join_links, RequestContext, Response};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::Auth;
use framework::view::globals::SiteGlobals;
use framework::view::render::Renderer;
use framework::view::value::{Value, ViewData};
use framework::view::Engine;

use crate::models::login_session::LoginSession;

const CLASS: &str = "SilverStripe\\SessionManager\\Controllers\\LoginSessionController";

/// url_segment (Director rule `loginsession//$ID`)
pub const URL_SEGMENT: &str = "loginsession";

/// allowed_actions
pub const ALLOWED_ACTIONS: &[&str] = &["remove"];

/// `LoginSessionController` for one request.
pub struct LoginSessionController<'a> {
    /// The request's data store.
    pub store: &'a DataStore,
    /// The request.
    pub req: &'a HttpRequest,
    /// The authentication state of the request (the current member).
    pub auth: &'a mut Auth,
    /// The template engine.
    pub engine: &'a Engine,
    /// The environment type (`dev`, `test` or `live`).
    pub env_type: &'a str,
}

/// The controller as the template scope of Controller::index()
struct ControllerData;

impl ViewData for ControllerData {
    fn lookup(&self, _name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        None
    }
}

impl LoginSessionController<'_> {
    /// RequestHandler::Link(): url_segment joined with the action
    pub fn link(action: Option<&str>) -> String {
        match action {
            Some(a) => join_links(&[URL_SEGMENT, a]),
            None => URL_SEGMENT.to_string(),
        }
    }

    /// Controller::handleRequest() for the URL after `loginsession`: url_handlers `DELETE $ID` => remove, then
    /// `$Action//$ID/$OtherID`; None for an unknown action (httpError 404)
    pub fn handle(&mut self, rest: &[&str]) -> Option<Response> {
        if self.req.method.eq_ignore_ascii_case("DELETE") && rest.len() <= 1 {
            return Some(self.remove(rest.first().copied()));
        }
        match rest.first() {
            None => Some(self.index()),
            Some(a) if ALLOWED_ACTIONS.iter().any(|x| x.eq_ignore_ascii_case(a)) => Some(self.remove(rest.get(1).copied())),
            Some(_) => None,
        }
    }

    /// Controller::index(): the default Controller template
    fn index(&self) -> Response {
        let ctx = RequestContext {
            scheme: "http".into(),
            host: self.req.host.clone(),
            url: self.req.path.trim_start_matches('/').to_string(),
            query: self.req.query.clone(),
        };
        let item = Value::Obj(Rc::new(ControllerData));
        let globals = SiteGlobals { controller: item.clone(), viewer: self.auth.member.clone(), env_type: self.env_type.to_string() };
        // the DataStore that DataLists of the templates query ($List)
        let _store = self.store.enter();
        let r = Renderer::new(self.engine, &ctx, &globals);
        let body = match self.engine.find_template(&[CLASS, "SilverStripe\\Control\\Controller"], None) {
            Some(t) => r.process(&t, item, HashMap::new()),
            None => String::new(),
        };
        Response {
            status: 200,
            headers: vec![("content-type", "text/html; charset=utf-8".into()), ("cache-control", "no-cache, must-revalidate".into())],
            body,
        }
    }

    /// remove(): 401 without a member, 400 for a bad token or ID, 404 for a session the member cannot revoke
    pub fn remove(&mut self, id: Option<&str>) -> Response {
        let t = &self.engine.i18n;
        if self.auth.member.is_none() {
            return json_response(&t.t(&format!("{CLASS}.YOUR_SESSION_HAS_EXPIRED"), "Your session has expired", &[]), 401);
        }
        // Validate CSRF token and ID parameter (SecurityToken::checkRequest())
        let token = self.req.header("x-securityid").map(str::to_string).or_else(|| self.req.request_var("SecurityID"));
        let expected = framework::security::security_token(&mut self.auth.session);
        let id = id.unwrap_or("");
        let token_ok = token.is_some_and(|t| !t.is_empty() && t == expected);
        if !token_ok || !framework::view::field_type::is_numeric(id) {
            return json_response(&t.t(&format!("{CLASS}.INVALID_REQUEST"), "Invalid request", &[]), 400);
        }
        let login_session = LoginSession::by_id(self.store, PhpValue::str(id).to_int());
        let member = self.auth.member.clone();
        let Some(login_session) = login_session.filter(|s| s.can_delete(member.as_deref())) else {
            // no difference between a missing session and one the member cannot revoke
            return json_response(
                &t.t(
                    &format!("{CLASS}.SESSION_COULD_NOT_BE_FOUND_OR_NO_LONGER_ACTIVE"),
                    "This session could not be found or is no longer active.",
                    &[],
                ),
                404,
            );
        };
        login_session.delete(self.store);
        json_response(&t.t(&format!("{CLASS}.REMOVE_SUCCESS"), "Successfully removed session.", &[]), 200)
    }
}

/// jsonResponse(): HTTPCacheControlMiddleware::disableCache()
fn json_response(message: &str, code: u16) -> Response {
    Response {
        status: code,
        headers: vec![
            ("content-type", "application/json".into()),
            ("cache-control", "no-cache, no-store, must-revalidate".into()),
        ],
        body: PhpValue::assoc(vec![("message", PhpValue::str(message))]).json_encode(),
    }
}
