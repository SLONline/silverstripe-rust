//! `SilverStripe\Security\MemberAuthenticator\LogoutHandler` – /Security/logout: the LogoutForm confirmation and the logout itself.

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
use crate::security::member_authenticator::{change_password_handler::ChangePasswordHandler, login_handler::LoginHandler, lost_password_handler::LostPasswordHandler};

/// `LogoutHandler`: handles the logout action.
pub struct LogoutHandler;

impl LogoutHandler {

    /// LogoutHandler::logoutForm()
    pub(crate) fn logout_form(s: &mut Security) -> LogoutForm {
        LogoutForm::new(&mut form_ctx!(s), LOGOUT_HANDLER_LINK, None)
    }

    /// LogoutHandler::logout()
    pub(crate) fn logout(s: &mut Security) -> Response {
        if s.auth.member.is_some() {
            let token = crate::security::security_token(&mut s.auth.session);
            if s.req.request_var("SecurityID").as_deref() != Some(token.as_str()) {
                s.set_session_message("Please click the button below to confirm that you wish to log out.", TYPE_WARNING);
                let form = Self::logout_form(s);
                return s.wrapped("logout", "Log out", Some(form.form), None);
            }
            s.auth.log_out(s.store, s.req);
        }
        // redirectAfterLogout()
        if let Some(back) = s.back_url() {
            return redirect(s.req, &back);
        }
        let link = match frh::get_return_referer(s.req) {
            Some(r) => {
                let rel = r.split_once(&s.req.host).map(|(_, p)| p.to_string()).unwrap_or(r);
                format!("Security/login?BackURL={}", urlencode(&rel))
            }
            None => "Security/login".to_string(),
        };
        redirect(s.req, &link)
    }

}
