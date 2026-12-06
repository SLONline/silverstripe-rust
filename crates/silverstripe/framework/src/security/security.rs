//! `SilverStripe\Security\Security` – the Security controller: routes /Security/login, /logout,
//! /lostpassword and /changepassword to the MemberAuthenticator handlers, renders their forms
//! wrapped in the page holder (renderWrappedController()) and keeps the session message.

#![allow(unused_imports)]
use std::collections::HashMap;
use std::rc::Rc;
use sea_query::{Alias, Expr, ExprTrait, Query};
use super::login_form::FormContext;
use super::logout_form::LogoutForm;
use super::member_authenticator::change_password_form::ChangePasswordForm;
use super::member_authenticator::lost_password_form::LostPasswordForm;
use super::member_authenticator::member_login_form::MemberLoginForm;
use super::password::{self, estimate_strength, ENTROPY_PASSWORD_VALIDATOR_STRENGTH};
use super::{authenticate, sha1_hex, Auth, Member};
use crate::control::email::Email;
use crate::control::request::HttpRequest;
use crate::control::session::random_hex;
use crate::control::{join_links, urlencode, RequestContext, Response};
use crate::forms::form::{Form, FormView};
use crate::forms::form_request_handler::{self as frh, redirect, FormRequestHandler};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_GOOD, TYPE_WARNING};
use crate::orm::{db_now, get_i64, get_str, DataStore};
use crate::php_serialize::PhpValue;
use crate::view::globals::SiteGlobals;
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value, ViewData};
use crate::view::Engine;
use super::member_authenticator::{change_password_handler::ChangePasswordHandler, login_handler::LoginHandler, logout_handler::LogoutHandler, lost_password_handler::LostPasswordHandler};




pub(crate) const AUTHENTICATOR: &str = "SilverStripe\\Security\\MemberAuthenticator\\MemberAuthenticator";
/// LoginHandler / LostPasswordHandler / ChangePasswordHandler / LogoutHandler::Link()
pub(crate) const LOGIN_HANDLER_LINK: &str = "/Security/login/default";
pub(crate) const LOST_PASSWORD_HANDLER_LINK: &str = "/Security/lostpassword";
pub(crate) const LOGOUT_HANDLER_LINK: &str = "/Security/logout";
pub(crate) const LOGIN_TITLE: &str = "Log in";
pub(crate) const CHANGE_TITLE: &str = "Change your password";
pub(crate) const LOGIN_LINK: &str = "/Security/login";
pub(crate) const CHANGE_LINK: &str = "/Security/changepassword";
/// Member.auto_login_token_lifetime
pub(crate) const AUTO_LOGIN_TOKEN_LIFETIME: i64 = 172800;
/// Security.allowed_actions
pub const ALLOWED_ACTIONS: &[&str] = &["basicauthlogin", "changepassword", "index", "login", "logout", "lostpassword", "ping"];

/// `Extension<Security>` (Security.extensions): hooks a module adds to the Security controller
pub trait SecurityExtension: Sync {
    /// beforeCallActionHandler(): the theme list SSViewer::set_themes() gets for the action, if any
    fn before_call_action_handler(&self, _action: &str) -> Option<&'static [&'static str]> {
        None
    }
    /// a method the extension adds to the template scope of Security (lower-cased name)
    fn lookup(&self, _name: &str, _locale: &str) -> Option<Value> {
        None
    }
}

static EXTENSIONS: std::sync::RwLock<Vec<&'static dyn SecurityExtension>> = std::sync::RwLock::new(Vec::new());

/// Security::add_extension()
pub fn add_extension(e: &'static dyn SecurityExtension) {
    EXTENSIONS.write().unwrap().push(e);
}

/// The themes set for the action by the extensions' beforeCallActionHandler() (the last one wins)
pub fn action_themes(action: &str) -> Option<&'static [&'static str]> {
    EXTENSIONS.read().unwrap().iter().filter_map(|e| e.before_call_action_handler(action)).last()
}

fn extension_lookup(name: &str, locale: &str) -> Option<Value> {
    EXTENSIONS.read().unwrap().iter().find_map(|e| e.lookup(name, locale))
}

pub(crate) const MEMBER_PASSWORD_CLASS: &str = "SilverStripe\\Security\\MemberPassword";
pub(crate) const LOGIN_ATTEMPT_CLASS: &str = "SilverStripe\\Security\\LoginAttempt";

/// `Security` controller state for one request.
pub struct Security<'a> {
    /// The data store.
    pub store: &'a DataStore,
    /// The current request.
    pub req: &'a HttpRequest,
    /// The request's authentication state.
    pub auth: &'a mut Auth,
    /// engine with the login themes ('$public', 'silverstripe/login-forms:login-forms', '$default')
    pub engine: &'a Engine,
    /// The environment type (`dev`, `test`, `live`).
    pub env_type: &'a str,
    /// `$SiteConfig` (provided by silverstripe/siteconfig)
    pub site_config: Value,
}

/// Security controller page (scope of Security.ss): Security::renderWrappedController() fragments
pub(crate) struct SecurityPage {
    title: String,
    form: Value,
    content: Option<String>,
    site_config: Value,
    /// session message rendered by Security::getSessionMessage()
    message: Option<(String, String)>,
    /// i18n::get_locale()
    locale: String,
}

impl ViewData for SecurityPage {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "title" => Value::text(self.title.as_str()),
            "form" => self.form.clone(),
            "siteconfig" => self.site_config.clone(),
            "message" => match &self.message {
                Some((m, _)) => Value::html(m.as_str()),
                None => Value::Null,
            },
            "content" => match (&self.message, &self.content) {
                (Some((m, _)), _) => Value::html(m.as_str()),
                (None, Some(c)) => Value::html(c.as_str()),
                _ => Value::Null,
            },
            "messagetype" => match &self.message {
                Some((_, t)) => Value::text(t.as_str()),
                None => Value::Null,
            },
            "metatags" | "alerttype" => Value::Null,
            _ => return extension_lookup(name, &self.locale),
        })
    }
}

/// The FormContext of a SecurityCtx (a macro: it borrows the session mutably next to the other fields)
macro_rules! form_ctx {
    ($s:expr) => {
        $crate::security::login_form::FormContext { req: $s.req, session: &mut $s.auth.session, current_user: $s.auth.member.clone(), t: &$s.engine.i18n }
    };
}
pub(crate) use form_ctx;

/// Symfony Email constraint (strict mode), reduced to the RFC 5322 dot-atom form
#[allow(dead_code)]
pub(crate) fn is_valid_email(v: &str) -> bool {
    let Some((local, domain)) = v.rsplit_once('@') else { return false };
    let atom = |s: &str, extra: &str| {
        !s.is_empty()
            && !s.starts_with('.')
            && !s.ends_with('.')
            && !s.contains("..")
            && s.chars().all(|c| c.is_alphanumeric() || extra.contains(c) || c == '.' || !c.is_ascii())
    };
    local.len() <= 64
        && atom(local, "!#$%&'*+/=?^_`{|}~-")
        && atom(domain, "-")
        && domain.split('.').all(|l| !l.starts_with('-') && !l.ends_with('-'))
}

/// The ViewData of an e-mail template: Member fields plus added data
pub(crate) struct EmailData {
    pub(crate) member: Member,
    pub(crate) extra: Vec<(&'static str, String)>,
}

impl ViewData for EmailData {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        if let Some((_, v)) = self.extra.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            return Some(Value::text(v.as_str()));
        }
        Some(match name {
            "firstname" => Value::opt_text(&self.member.first_name),
            "surname" => Value::opt_text(&self.member.surname),
            "email" => Value::opt_text(&self.member.email),
            "name" => Value::text(self.member.name()),
            "id" => Value::Int(self.member.id),
            _ => return None,
        })
    }
}

impl Security<'_> {
    /// Route `/Security/...`; None = not handled here (404)
    pub fn handle(&mut self, action: &str, rest: &[&str]) -> Option<Response> {
        let post = self.req.is_post();
        match (action, rest) {
            ("login", []) | ("login", ["default"]) => Some(LoginHandler::login_page(self)),
            ("login", ["default", "LoginForm"]) if post => Some(LoginHandler::do_login(self)),
            ("logout", _) => Some(LogoutHandler::logout(self)),
            ("lostpassword", []) => Some(LostPasswordHandler::lost_password_page(self)),
            ("lostpassword", ["passwordsent"]) => Some(LostPasswordHandler::password_sent(self)),
            ("lostpassword", [f]) if post && f.eq_ignore_ascii_case("lostPasswordForm") => Some(LostPasswordHandler::forgot_password(self)),
            ("changepassword", []) => Some(ChangePasswordHandler::change_password(self)),
            ("changepassword", [f]) if post && f.eq_ignore_ascii_case("ChangePasswordForm") => Some(ChangePasswordHandler::do_change_password(self)),
            _ => None,
        }
    }

    pub(crate) fn back_url(&self) -> Option<String> {
        frh::get_back_url(self.req)
    }

    /// Security::permissionFailure() for a logged-in member: the 'alreadyLoggedIn' message, then
    /// `Security::login()` for a new `GET /` request; returns the fragments renderWrappedController()
    /// customises the page holder with: the login form and the session message (shown once)
    pub fn permission_failure_fragments(&mut self) -> (Value, Option<String>) {
        let message = self.engine.translate(
            "SilverStripe\\Security\\Security.ALREADYLOGGEDIN",
            "You don't have access to this page.  If you have another account that can access that page, you can log in again below.",
        );
        self.set_session_message(&message, "warning");
        let form = LoginHandler::build_login_form(self).form;
        // Form::forTemplate() -> clearMessage() -> clearFormState()
        form.clear_form_state(&mut self.auth.session);
        // Security::getSessionMessage()
        let message = self.auth.session.get_str("Security.Message.message").filter(|m| !m.is_empty()).map(|m| {
            let ty = self.auth.session.get_str("Security.Message.type").unwrap_or_default();
            format!("<p class=\"message {}\">{}</p>", raw2xml(&ty), raw2xml(&m))
        });
        self.auth.session.clear("Security.Message");
        (Value::Obj(Rc::new(FormView(form))), message)
    }

    /// Security::setSessionMessage()
    pub(crate) fn set_session_message(&mut self, message: &str, ty: &str) {
        let s = &mut self.auth.session;
        s.set("Security.Message.message", PhpValue::str(message));
        s.set("Security.Message.type", PhpValue::str(ty));
        s.set("Security.Message.cast", PhpValue::str("text"));
    }

    /// The request context and globals of a Renderer (FormRequestHandler renders the form for an ajax response)
    pub(crate) fn renderer_parts(&self) -> (RequestContext, SiteGlobals) {
        let ctx = RequestContext {
            scheme: self.req.scheme().into(),
            host: self.req.host.clone(),
            url: self.req.path.trim_start_matches('/').to_string(),
            query: self.req.query.clone(),
        };
        let globals = SiteGlobals { controller: Value::Null, viewer: self.auth.member.clone(), env_type: self.env_type.to_string() };
        (ctx, globals)
    }

    pub(crate) fn render(&self, action: &str, page: Rc<SecurityPage>) -> String {
        let ctx = RequestContext {
            scheme: self.req.scheme().into(),
            host: self.req.host.clone(),
            url: self.req.path.trim_start_matches('/').to_string(),
            query: self.req.query.clone(),
        };
        let item = Value::Obj(page);
        let globals = SiteGlobals { controller: item.clone(), viewer: self.auth.member.clone(), env_type: self.env_type.to_string() };
        // the DataStore that DataLists of the templates query ($List)
        let _store = self.store.enter();
        let r = Renderer::new(self.engine, &ctx, &globals);
        let a = format!("SilverStripe\\Security\\Security_{action}");
        let b = format!("Security_{action}");
        match self.engine.find_template(&[&a, "SilverStripe\\Security\\Security", &b, "Security", "BlankPage"], None) {
            Some(t) => r.process(&t, item, HashMap::new()),
            None => String::new(),
        }
    }

    /// Security::renderWrappedController()
    pub(crate) fn wrapped(&mut self, action: &str, title: &str, form: Option<Rc<Form>>, content: Option<&str>) -> Response {
        let form = form.map(|f| {
            // Form::forTemplate() -> clearMessage() -> clearFormState()
            f.clear_form_state(&mut self.auth.session);
            Value::Obj(Rc::new(FormView(f)))
        });
        // Security::getSessionMessage(): shown once
        let message = self.auth.session.get_str("Security.Message.message").filter(|m| !m.is_empty()).map(|m| {
            let ty = self.auth.session.get_str("Security.Message.type").unwrap_or_default();
            (format!("<p class=\"message {}\">{}</p>", raw2xml(&ty), raw2xml(&m)), ty)
        });
        self.auth.session.clear("Security.Message");
        let page = Rc::new(SecurityPage {
            title: title.into(),
            form: form.unwrap_or(Value::Null),
            content: content.map(str::to_string),
            site_config: self.site_config.clone(),
            message,
            locale: self.engine.i18n.locale.clone(),
        });
        let has_form = !matches!(page.form, Value::Null);
        let body = self.render(action, page);
        let mut headers = vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("x-frame-options", "SAMEORIGIN".into()),
            ("x-robots-tag", "noindex, nofollow".into()),
        ];
        if !has_form {
            // only Form::forTemplate() disables the HTTP cache; the controller adds the ETag
            headers.push(("cache-control", "no-cache, must-revalidate".into()));
        }
        Response { status: 200, headers, body }
    }
}
