//! `SilverStripe\Security\MemberAuthenticator\LostPasswordHandler` – /Security/lostpassword: the form, forgotPassword() and the reset e-mail
//! with the auto-login token.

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
use crate::security::member_authenticator::{change_password_handler::ChangePasswordHandler, login_handler::LoginHandler, logout_handler::LogoutHandler};

/// `LostPasswordHandler`: handles the lost-password action and form.
pub struct LostPasswordHandler;

impl LostPasswordHandler {

    /// LostPasswordHandler::lostPasswordForm()
    pub(crate) fn lost_password_form(s: &mut Security) -> MemberLoginForm {
        LostPasswordForm::new(&mut form_ctx!(s), LOST_PASSWORD_HANDLER_LINK, AUTHENTICATOR, "lostPasswordForm", false)
    }

    pub(crate) fn lost_password_page(s: &mut Security) -> Response {
        let form = Self::lost_password_form(s);
        s.wrapped(
            "lostpassword",
            "Lost Password",
            Some(form.form),
            Some("<p>Enter your e-mail address and we will send you a link with which you can reset your password</p>"),
        )
    }

    pub(crate) fn password_sent(s: &mut Security) -> Response {
        s.wrapped(
            "lostpassword",
            "Password reset link sent",
            None,
            Some("<p>Thank you. A reset link has been sent, provided an account exists for this email address.</p>"),
        )
    }

    /// FormRequestHandler::httpSubmission() with LostPasswordHandler::forgotPassword()
    pub(crate) fn forgot_password(s: &mut Security) -> Response {
        let form = Self::lost_password_form(s);
        let handler = FormRequestHandler::new(form.form.clone());
        let (ctx, globals) = s.renderer_parts();
        // the DataStore that DataLists of the templates query ($List)
        let _store = s.store.enter();
        let r = Renderer::new(s.engine, &ctx, &globals);
        let submission = match handler.http_submission(s.req, &mut s.auth.session, &s.engine.i18n, Some(&r)) {
            Ok(s) => s,
            Err(r) => return r,
        };
        if submission.func_name.as_deref() != Some("forgotPassword") {
            return frh::http_error(404, "Could not find a suitable form-action callback function");
        }
        let data = submission.vars;
        let email = data.get("Email").filter(|v| v.truthy()).map(|v| v.to_php_string());
        // validateForgotPasswordData()
        let Some(email) = email else {
            let message = s.engine.i18n.t(
                "SilverStripe\\Security\\Member.ENTEREMAIL",
                "Please enter an email address to get a password reset link.",
                &[],
            );
            form.form.session_message(&mut s.auth.session, &message, "bad", CAST_TEXT);
            // redirectToLostPassword()
            return redirect(s.req, &frh::add_back_url_param(s.req, LOST_PASSWORD_HANDLER_LINK));
        };
        let started = std::time::Instant::now();
        if let Some(member) = Member::by_email(s.store, &email) {
            let token = Self::generate_autologin_token(s, &member);
            Self::send_password_reset(s, &member, &token);
        }
        // Security::withMinimumExecutionTime()
        if let Some(rest) = std::time::Duration::from_millis(1000).checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
        // redirectToSuccess()
        redirect(s.req, &frh::add_back_url_param(s.req, "/Security/lostpassword/passwordsent"))
    }

    /// Member::generateAutologinTokenAndStoreHash()
    pub(crate) fn generate_autologin_token(s: &Security, member: &Member) -> String {
        let (token, hash) = loop {
            // RandomGenerator::randomToken() (whirlpool: 128 hex characters)
            let token = random_hex(64);
            let hash = member.encrypt_with_user_settings(&token).unwrap_or_default();
            let taken = s.store.rows(
                &Query::select()
                    .column(Alias::new("ID"))
                    .from(Alias::new("Member"))
                    .and_where(Expr::col(Alias::new("AutoLoginHash")).eq(hash.clone()))
                    .to_owned(),
            );
            if taken.is_empty() {
                break (token, hash);
            }
        };
        let expires = (chrono::Utc::now() + chrono::Duration::seconds(AUTO_LOGIN_TOKEN_LIFETIME)).format("%Y-%m-%d %H:%M:%S").to_string();
        member.update(s.store, vec![("AutoLoginHash", hash.into()), ("AutoLoginExpired", expires.into())]);
        token
    }

    /// LostPasswordHandler::sendEmail()
    pub(crate) fn send_password_reset(s: &Security, member: &Member, token: &str) {
        let link = format!("{CHANGE_LINK}?m={}&t={token}", member.id);
        let ctx = RequestContext { scheme: s.req.scheme().into(), host: s.req.host.clone(), url: String::new(), query: None };
        let item: Value = Value::Obj(Rc::new(EmailData {
            member: member.clone(),
            extra: vec![("PasswordResetLink", format!("{}://{}{link}", s.req.scheme(), s.req.host))],
        }));
        let globals = SiteGlobals { controller: item.clone(), viewer: s.auth.member.clone(), env_type: s.env_type.to_string() };
        // the DataStore that DataLists of the templates query ($List)
        let _store = s.store.enter();
        let r = Renderer::new(s.engine, &ctx, &globals);
        let Some(t) = s.engine.find_template(&["SilverStripe\\Control\\Email\\ForgotPasswordEmail"], None) else { return };
        let html = r.render_template(&t, item, HashMap::new());
        let to = member.email.clone().unwrap_or_default();
        Email::new(&Email::default_from(&s.req.host), &to, "Your password reset link", html).send();
    }

}
