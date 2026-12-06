//! `SilverStripe\Security\MemberAuthenticator\LoginHandler` – /Security/login: the MemberLoginForm and doLogin(), with the redirect to the
//! change-password form when the password has expired.

#![allow(unused_imports)]
use std::collections::HashMap;
use std::rc::Rc;
use sea_query::{Alias, Expr, ExprTrait, Query};
use crate::security::login_form::FormContext;
use crate::security::logout_form::LogoutForm;
use crate::security::member_authenticator::change_password_form::ChangePasswordForm;
use crate::security::member_authenticator::lost_password_form::LostPasswordForm;
use crate::security::member_authenticator::member_login_form::MemberLoginForm;
use crate::security::password::{self, estimate_strength, ENTROPY_PASSWORD_VALIDATOR_STRENGTH};
use crate::security::{authenticate, sha1_hex, Auth, Member};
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
use crate::security::security::*;
use crate::security::security::form_ctx;
use crate::security::member_authenticator::{change_password_handler::ChangePasswordHandler, logout_handler::LogoutHandler, lost_password_handler::LostPasswordHandler};

/// `LoginHandler`: handles the login action and form.
pub struct LoginHandler;

impl LoginHandler {

    /// LoginHandler::loginForm()
    pub(crate) fn build_login_form(s: &mut Security) -> MemberLoginForm {
        MemberLoginForm::new(&mut form_ctx!(s), LOGIN_HANDLER_LINK, AUTHENTICATOR, "LoginForm", None, None, true)
    }

    pub(crate) fn login_page(s: &mut Security) -> Response {
        let form = Self::build_login_form(s);
        s.wrapped("login", LOGIN_TITLE, Some(form.form), None)
    }

    /// FormRequestHandler::httpSubmission() with the form's action: LoginHandler::doLogin()
    pub(crate) fn do_login(s: &mut Security) -> Response {
        let form = Self::build_login_form(s);
        let handler = FormRequestHandler::new(form.form.clone());
        let (ctx, globals) = s.renderer_parts();
        // the DataStore that DataLists of the templates query ($List)
        let _store = s.store.enter();
        let r = Renderer::new(s.engine, &ctx, &globals);
        let submission = match handler.http_submission(s.req, &mut s.auth.session, &s.engine.i18n, Some(&r)) {
            Ok(s) => s,
            Err(r) => return r,
        };
        if submission.func_name.as_deref() != Some("doLogin") {
            return frh::http_error(404, "Could not find a suitable form-action callback function");
        }
        let data = submission.vars;
        let email = data.get("Email").map(|v| v.to_php_string()).unwrap_or_default();
        let password = data.get("Password").map(|v| v.to_php_string()).unwrap_or_default();
        match authenticate(s.store, &email, &password, s.req) {
            Ok(member) => {
                // Security.autologin_enabled
                let remember = data.has_key("Remember");
                s.auth.session.clear("BackURL");
                s.auth.log_in(s.store, member, remember, s.req);
                // redirectAfterSuccessfulLogin()
                s.auth.session.clear("SessionForms.MemberLoginForm.Email");
                s.auth.session.clear("SessionForms.MemberLoginForm.Remember");
                if s.auth.member.as_ref().is_some_and(|m| m.is_password_expired()) {
                    return Self::redirect_to_change_password(s);
                }
                if let Some(back) = s.back_url() {
                    return redirect(s.req, &back);
                }
                let first = s.auth.member.as_ref().and_then(|m| m.first_name.clone()).unwrap_or_default();
                let message = s.engine.i18n.t("SilverStripe\\Security\\Member.WELCOMEBACK", "Welcome back, {firstname}", &[("firstname", first)]);
                s.set_session_message(&message, TYPE_GOOD);
                // LoginHandler::getReturnReferer() is its own link
                let url = s.back_url().unwrap_or_else(|| LOGIN_HANDLER_LINK.into());
                redirect(s.req, &url)
            }
            Err(msg) => {
                form.form.session_message(&mut s.auth.session, &msg, "bad", CAST_TEXT);
                // Failed login
                if data.has_key("Email") {
                    let remember = data.has_key("Remember");
                    s.auth.session.set("SessionForms.MemberLoginForm.Email", data.get("Email").cloned().unwrap_or(PhpValue::Null));
                    s.auth.session.set("SessionForms.MemberLoginForm.Remember", PhpValue::Bool(remember));
                }
                // Fail to login redirects back to form
                handler.redirect_back_to_form(s.req)
            }
        }
    }

    /// LoginHandler::redirectToChangePassword()
    pub(crate) fn redirect_to_change_password(s: &mut Security) -> Response {
        let back = s.back_url();
        let cp = ChangePasswordForm::new(&mut form_ctx!(s), LOGIN_HANDLER_LINK, "ChangePasswordForm", back, None);
        let message = s.engine.i18n.t("SilverStripe\\Security\\Member.PASSWORDEXPIRED", "Your password has expired. Please choose a new one.", &[]);
        cp.form.session_message(&mut s.auth.session, &message, TYPE_GOOD, CAST_TEXT);
        redirect(s.req, &frh::add_back_url_param(s.req, CHANGE_LINK))
    }

}
