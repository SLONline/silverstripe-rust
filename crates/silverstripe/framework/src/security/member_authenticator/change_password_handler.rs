//! `SilverStripe\Security\MemberAuthenticator\ChangePasswordHandler` – /Security/changepassword: the auto-login token check, the form and
//! doChangePassword() with the PasswordValidator history check.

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
use crate::security::validation::password_validator::PasswordValidator;
use crate::security::member_authenticator::{login_handler::LoginHandler, logout_handler::LogoutHandler, lost_password_handler::LostPasswordHandler};

/// `ChangePasswordHandler`: handles the change-password action.
pub struct ChangePasswordHandler;

impl ChangePasswordHandler {

    /// ChangePasswordHandler::changePasswordForm()
    pub(crate) fn change_password_form(s: &mut Security) -> ChangePasswordForm {
        let back = s.back_url();
        let check = s.auth.member.clone().map(|m| Rc::new(move |p: &str| check_password(&m, p)) as Rc<dyn Fn(&str) -> bool>);
        ChangePasswordForm::new(&mut form_ctx!(s), CHANGE_LINK, "ChangePasswordForm", back, check)
    }

    pub(crate) fn change_password_page(s: &mut Security, content: &str) -> Response {
        let form = Self::change_password_form(s);
        s.wrapped("changepassword", CHANGE_TITLE, Some(form.form), Some(content))
    }

    pub(crate) fn invalid_token_page(s: &mut Security) -> Response {
        s.wrapped(
            "changepassword",
            CHANGE_TITLE,
            None,
            Some("<p>The password reset link is invalid or expired.</p><p>You can request a new one <a href=\"/Security/lostpassword\">here</a> or change your password after you <a href=\"/Security/login\">log in</a>.</p>"),
        )
    }

    pub(crate) fn member_where(s: &Security, col: &str, val: &str, unexpired: bool) -> Option<Member> {
        let mut q = Query::select();
        q.column(Alias::new("ID")).from(Alias::new("Member")).and_where(Expr::col(Alias::new(col)).eq(val)).limit(1);
        if unexpired {
            q.and_where(Expr::col(Alias::new("AutoLoginExpired")).gt(db_now()));
        }
        let rows = s.store.rows(&q);
        rows.first().and_then(|r| Member::by_id(s.store, get_i64(r, "ID")))
    }

    pub(crate) fn member_auto_login_hash(s: &Security, id: i64) -> Option<String> {
        let rows = s.store.rows(
            &Query::select().column(Alias::new("AutoLoginHash")).from(Alias::new("Member")).and_where(Expr::col(Alias::new("ID")).eq(id)).to_owned(),
        );
        rows.first().and_then(|r| get_str(r, "AutoLoginHash"))
    }

    /// ChangePasswordHandler::changepassword()
    pub(crate) fn change_password(s: &mut Security) -> Response {
        let m = s.req.get_var("m");
        let t = s.req.get_var("t");
        let member = m.as_deref().and_then(|m| Member::by_id(s.store, m.trim().parse::<i64>().unwrap_or(0)));
        if let (Some(t), Some(member)) = (&t, &member) {
            // validateAutoLoginToken()
            let valid = member
                .encrypt_with_user_settings(t)
                .and_then(|h| Self::member_where(s, "AutoLoginHash", &h, true))
                .is_some_and(|x| x.id == member.id);
            if !valid {
                return Self::invalid_token_page(s);
            }
            let temp = loop {
                let h = format!("{}{}", random_hex(16), random_hex(16));
                if Self::member_where(s, "AutoLoginTempHash", &h, false).is_none() {
                    break h;
                }
            };
            member.update(s.store, vec![("AutoLoginTempHash", temp.clone().into())]);
            return redirect(s.req, &join_links(&[CHANGE_LINK, &format!("?th={temp}")]));
        }
        if t.is_some() || m.is_some() {
            return Self::invalid_token_page(s);
        }
        if let Some(th) = s.req.get_var("th") {
            let Some(member) = Self::member_where(s, "AutoLoginTempHash", &th, false) else { return Self::invalid_token_page(s) };
            member.update(s.store, vec![("AutoLoginTempHash", sea_query::Value::String(None))]);
            let hash = Self::member_auto_login_hash(s, member.id);
            // setSessionToken($member, $hash, true)
            if s.auth.member.is_some() {
                s.auth.log_out(s.store, s.req);
            }
            s.auth.session.regenerate_session_id();
            s.auth.session.set("AutoLoginHash", hash.map(PhpValue::Str).unwrap_or(PhpValue::Null));
        }
        // createChangePasswordResponse()
        if let Some(hash) = s.auth.session.get_str("AutoLoginHash").filter(|h| !h.is_empty()) {
            if Self::member_where(s, "AutoLoginHash", &hash, false).is_none() {
                return Self::invalid_token_page(s);
            }
            return Self::change_password_page(s, "<p>Please enter a new password.</p>");
        }
        if s.auth.member.is_some() {
            return Self::change_password_page(s, "<p>You can change your password below.</p>");
        }
        // Security::permissionFailure()
        let request_url = format!("/{}", s.req.path.trim_start_matches('/'));
        let request_url = match s.req.query.as_deref().filter(|q| !q.is_empty()) {
            Some(_) => {
                let vars = s.req.get_vars();
                format!("{request_url}?{}", crate::control::build_query(&vars))
            }
            None => request_url,
        };
        s.set_session_message("You must be logged in in order to change your password!", TYPE_WARNING);
        s.auth.session.set("BackURL", PhpValue::str(request_url.clone()));
        redirect(s.req, &join_links(&["Security/login", &format!("?BackURL={}", urlencode(&request_url))]))
    }

    /// ChangePasswordHandler::redirectBackToForm()
    pub(crate) fn change_password_back(s: &Security) -> Response {
        redirect(s.req, &frh::add_back_url_param(s.req, CHANGE_LINK))
    }

    /// FormRequestHandler::httpSubmission() with ChangePasswordHandler::doChangePassword()
    pub(crate) fn do_change_password(s: &mut Security) -> Response {
        let form = Self::change_password_form(s);
        let handler = FormRequestHandler::new(form.form.clone());
        let (ctx, globals) = s.renderer_parts();
        // the DataStore that DataLists of the templates query ($List)
        let _store = s.store.enter();
        let r = Renderer::new(s.engine, &ctx, &globals);
        let submission = match handler.http_submission(s.req, &mut s.auth.session, &s.engine.i18n, Some(&r)) {
            Ok(s) => s,
            Err(r) => return r,
        };
        if submission.func_name.as_deref() != Some("doChangePassword") {
            return frh::http_error(404, "Could not find a suitable form-action callback function");
        }
        let data = submission.vars;
        let pw = |k: &str| data.get("Password").and_then(|p| p.get(k)).cloned();
        // The user was logged in, check the current password
        if let Some(m) = s.auth.member.clone() {
            let current = pw("_CurrentPassword").map(|v| v.to_php_string()).unwrap_or_default();
            if !check_password(&m, &current) {
                let message = s.engine.i18n.t(
                    "SilverStripe\\Security\\Member.ERRORPASSWORDNOTMATCH",
                    "Your current password does not match, please try again",
                    &[],
                );
                form.form.session_message(&mut s.auth.session, &message, "bad", CAST_TEXT);
                return Self::change_password_back(s);
            }
        }
        let member = match s.auth.member.clone() {
            Some(m) => (*m).clone(),
            None => {
                let Some(hash) = s.auth.session.get_str("AutoLoginHash").filter(|h| !h.is_empty()) else {
                    return redirect(s.req, &frh::add_back_url_param(s.req, LOGIN_LINK));
                };
                match Self::member_where(s, "AutoLoginHash", &hash, true) {
                    Some(m) => m,
                    None => {
                        s.auth.session.clear("AutoLoginHash");
                        return Self::invalid_token_page(s);
                    }
                }
            }
        };
        // Check the new password
        let new = pw("_Password").filter(|v| v.truthy()).map(|v| v.to_php_string());
        let Some(new) = new else {
            let message =
                s.engine.i18n.t("SilverStripe\\Security\\Member.EMPTYNEWPASSWORD", "The new password can't be empty, please try again", &[]);
            form.form.session_message(&mut s.auth.session, &message, "bad", CAST_TEXT);
            return Self::change_password_back(s);
        };
        // Fail if passwords do not match
        if pw("_ConfirmPassword") != Some(PhpValue::Str(new.clone())) {
            let message =
                s.engine.i18n.t("SilverStripe\\Security\\Member.ERRORNEWPASSWORD", "You have entered your new password differently, try again", &[]);
            form.form.session_message(&mut s.auth.session, &message, "bad", CAST_TEXT);
            return Self::change_password_back(s);
        }
        // Member::changePassword() -> validate() -> EntropyPasswordValidator
        let mut result = ValidationResult::new();
        if i64::from(estimate_strength(&new)) < ENTROPY_PASSWORD_VALIDATOR_STRENGTH {
            result.add_error("The password strength is too low. Please use a stronger password.", "error");
        }
        if result.is_valid {
            result.combine_and(&PasswordValidator::default().validate(s.store, &new, member.id));
        }
        if !result.is_valid {
            form.form.set_session_validation_result(&mut s.auth.session, &result, false);
            return Self::change_password_back(s);
        }
        // write(): encryptPassword() with a new salt, then MemberPassword::log()
        let salt = password::blowfish_salt();
        let hash = password::blowfish(&new, &salt).unwrap_or_default();
        member.update(
            s.store,
            vec![
                ("Password", hash.clone().into()),
                ("Salt", salt.clone().into()),
                ("PasswordEncryption", "blowfish".into()),
                ("PasswordExpiry", sea_query::Value::String(None)),
                ("AutoLoginHash", sea_query::Value::String(None)),
            ],
        );
        let now = db_now();
        s.store.exec(
            Query::insert()
                .into_table(Alias::new("MemberPassword"))
                .columns(["ClassName", "LastEdited", "Created", "Password", "Salt", "PasswordEncryption", "MemberID"].map(Alias::new))
                .values_panic([
                    MEMBER_PASSWORD_CLASS.into(),
                    now.clone().into(),
                    now.clone().into(),
                    hash.into(),
                    salt.into(),
                    "blowfish".into(),
                    member.id.into(),
                ])
                .to_string(sea_query::MysqlQueryBuilder),
        );
        // login_recording
        s.store.exec(
            Query::insert()
                .into_table(Alias::new("LoginAttempt"))
                .columns(["ClassName", "LastEdited", "Created", "EmailHashed", "Status", "IP", "MemberID"].map(Alias::new))
                .values_panic([
                    LOGIN_ATTEMPT_CLASS.into(),
                    now.clone().into(),
                    now.clone().into(),
                    member.email.as_deref().map(sha1_hex).into(),
                    "Success".into(),
                    s.req.ip.clone().into(),
                    member.id.into(),
                ])
                .to_string(sea_query::MysqlQueryBuilder),
        );
        member.update(
            s.store,
            vec![
                ("LockedOutUntil", sea_query::Value::String(None)),
                ("FailedLoginCount", 0.into()),
                ("AutoLoginExpired", now.into()),
            ],
        );
        let member = Member::by_id(s.store, member.id).unwrap_or(member);
        if !member.is_locked_out(s.store) {
            s.auth.log_in(s.store, member, false, s.req);
        }
        s.auth.session.clear("AutoLoginHash");
        match s.back_url().filter(|b| b != CHANGE_LINK) {
            Some(b) => redirect(s.req, &b),
            None => redirect(s.req, LOGIN_LINK),
        }
    }
}

/// MemberAuthenticator::checkPassword() (no login attempt is recorded)
fn check_password(member: &Member, password: &str) -> bool {
    let hash = member.password.clone().unwrap_or_default();
    match member.password_encryption.as_deref() {
        Some("blowfish") => bcrypt::verify(password, &hash).unwrap_or(false),
        Some("none") | None => hash == password,
        Some(a) => password::encrypt(a, password, member.salt.as_deref().unwrap_or("")).is_some_and(|h| h == hash),
    }
}

