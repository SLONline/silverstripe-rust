//! `SilverStripe\Security\MemberAuthenticator\MemberAuthenticator` – log in with e-mail and password:
//! authenticate() (lock out, failed / successful log in, the log in attempt record, minimum execution
//! time) and checkPassword().

use crate::control::request::HttpRequest;
use crate::orm::DataStore;
use crate::security::default_admin_service::DefaultAdminService;
use crate::security::login_attempt::LoginAttempt;
use crate::security::member::LOCK_OUT_DELAY_MINS;
use crate::security::Member;

/// `MemberAuthenticator`: authenticates members with e-mail and password.
pub struct MemberAuthenticator;

impl MemberAuthenticator {
    /// MemberAuthenticator::checkPassword(): validateCanLogin() (not locked out), the default admin's credentials or the
    /// encryptor's check of a non-blank password without a NUL byte (no login attempt is recorded)
    pub fn check_password(store: &DataStore, member: &Member, password: &str) -> bool {
        if member.is_locked_out(store) {
            return false;
        }
        let email = member.email.as_deref().unwrap_or("");
        let default_admin = DefaultAdminService::credentials().filter(|(u, _)| !u.is_empty());
        // DefaultAdminService::isDefaultAdminCredentials()
        if default_admin.is_some_and(|(u, p)| u == email && !p.is_empty() && p == password) {
            return true;
        }
        // DefaultAdminService::isDefaultAdmin()
        if default_admin.is_some_and(|(u, _)| u == email) || password.is_empty() || password.contains('\0') {
            return false;
        }
        let hash = member.password.clone().unwrap_or_default();
        match member.password_encryption.as_deref() {
            Some("blowfish") => bcrypt::verify(password, &hash).unwrap_or(false),
            Some("none") | None => hash == password,
            Some(a) => super::super::password_encryptor::encrypt(a, password, member.salt.as_deref().unwrap_or("")).is_some_and(|h| h == hash),
        }
    }

    /// MemberAuthenticator::authenticate() – returns the member or the error message
    pub fn authenticate(store: &DataStore, email: &str, password: &str, req: &HttpRequest) -> Result<Member, String> {
        const WRONG: &str = "The provided details don't seem to be correct. Please try again.";
        let started = std::time::Instant::now();
        let member = if email.is_empty() { None } else { Member::by_email(store, email) };
        let mut error: Option<String> = None;
        match &member {
            Some(m) => {
                if m.is_locked_out(store) {
                    error = Some(format!(
                        "Your account has been temporarily disabled because of too many failed attempts at logging in. Please try again in {LOCK_OUT_DELAY_MINS} minutes."
                    ));
                } else {
                    let hash = m.password.clone().unwrap_or_default();
                    let default_admin = DefaultAdminService::credentials().filter(|(u, _)| !u.is_empty() && u == email);
                    let ok = match default_admin {
                        // DefaultAdminService::isDefaultAdminCredentials()
                        Some((_, p)) => !p.is_empty() && p == password,
                        None => {
                            !password.is_empty()
                                && !password.contains('\0')
                                && bcrypt::verify(password, &hash).unwrap_or(false)
                        }
                    };
                    if !ok {
                        error = Some(WRONG.into());
                    }
                }
                match &error {
                    Some(_) => m.register_failed_login(store),
                    None => m.register_successful_login(store),
                }
            }
            None => error = Some(WRONG.into()),
        }

        // recordLoginAttempt()
        let (status, member_id) = match (&error, &member) {
            (None, Some(m)) => ("Success", m.id),
            (_, Some(m)) => ("Failure", m.id),
            _ => ("Failure", 0),
        };
        LoginAttempt::record(store, email, status, &req.ip, member_id);

        // Security::withMinimumExecutionTime() – secure_min_execution_time = 1000 ms
        let min = std::time::Duration::from_millis(1000);
        if let Some(rest) = min.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }

        match (error, member) {
            (None, Some(m)) => Ok(m),
            (Some(e), _) => Err(e),
            (None, None) => Err(WRONG.into()),
        }
    }
}

impl crate::security::authenticator::Authenticator for MemberAuthenticator {
    /// supportedServices(): LOGIN | LOGOUT | CHANGE_PASSWORD | RESET_PASSWORD | CHECK_PASSWORD
    fn supported_services(&self) -> i64 {
        use crate::security::authenticator::*;
        LOGIN | LOGOUT | CHANGE_PASSWORD | RESET_PASSWORD | CHECK_PASSWORD
    }

    /// getLoginHandler($link): LoginHandler::create($link, $this)
    fn get_login_handler(&self, link: &str) -> Option<crate::security::authenticator::HandlerWithLink> {
        use crate::security::authenticator::{Handler, HandlerWithLink};
        Some(HandlerWithLink { link: link.to_string(), handler: Handler::Login(super::login_handler::LoginHandler) })
    }

    /// getLogoutHandler($link): LogoutHandler::create($link, $this)
    fn get_log_out_handler(&self, link: &str) -> Option<crate::security::authenticator::HandlerWithLink> {
        use crate::security::authenticator::{Handler, HandlerWithLink};
        Some(HandlerWithLink { link: link.to_string(), handler: Handler::Logout(super::logout_handler::LogoutHandler) })
    }

    /// getChangePasswordHandler($link): ChangePasswordHandler::create($link, $this)
    fn get_change_password_handler(&self, link: &str) -> Option<crate::security::authenticator::HandlerWithLink> {
        use crate::security::authenticator::{Handler, HandlerWithLink};
        Some(HandlerWithLink { link: link.to_string(), handler: Handler::ChangePassword(super::change_password_handler::ChangePasswordHandler) })
    }

    /// getLostPasswordHandler($link): LostPasswordHandler::create($link, $this)
    fn get_lost_password_handler(&self, link: &str) -> Option<crate::security::authenticator::HandlerWithLink> {
        use crate::security::authenticator::{Handler, HandlerWithLink};
        Some(HandlerWithLink { link: link.to_string(), handler: Handler::LostPassword(super::lost_password_handler::LostPasswordHandler) })
    }

    /// authenticate($data, $request, &$result): `Email` and `Password` of $data
    fn authenticate(&self, ds: &DataStore, data: &std::collections::HashMap<String, String>, request: &HttpRequest, result: &mut crate::core::validation::ValidationResult) -> Option<Member> {
        let email = data.get("Email").map(String::as_str).unwrap_or("");
        let password = data.get("Password").map(String::as_str).unwrap_or("");
        match MemberAuthenticator::authenticate(ds, email, password, request) {
            Ok(m) => Some(m),
            Err(e) => {
                result.add_error(&e, "error");
                None
            }
        }
    }

    /// checkPassword($member, $password, &$result): validateCanLogin(), then the credentials
    fn check_password(&self, ds: &DataStore, member: &Member, password: &str, result: &mut crate::core::validation::ValidationResult) {
        if member.is_locked_out(ds) {
            result.add_error(
                &format!("Your account has been temporarily disabled because of too many failed attempts at logging in. Please try again in {LOCK_OUT_DELAY_MINS} minutes."),
                "error",
            );
            return;
        }
        if !MemberAuthenticator::check_password(ds, member, password) {
            result.add_error("The provided details don't seem to be correct. Please try again.", "error");
        }
    }
}
