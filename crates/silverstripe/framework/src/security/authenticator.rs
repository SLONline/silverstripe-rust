//! `SilverStripe\Security\Authenticator` (interface) – a way of logging in: the services it supports
//! (bitmask), the request handlers of those services and the credential checks. MemberAuthenticator
//! implements it; the DataStore is the PHP global DB.

use std::collections::HashMap;

use crate::control::request::HttpRequest;
use crate::core::validation::ValidationResult;
use crate::orm::DataStore;
use crate::security::member_authenticator::change_password_handler::ChangePasswordHandler;
use crate::security::member_authenticator::login_handler::LoginHandler;
use crate::security::member_authenticator::logout_handler::LogoutHandler;
use crate::security::member_authenticator::lost_password_handler::LostPasswordHandler;
use crate::security::Member;

/// Authenticator::LOGIN: can log a user in
pub const LOGIN: i64 = 1;
/// Authenticator::LOGOUT: can log a user out
pub const LOGOUT: i64 = 2;
/// Authenticator::CHANGE_PASSWORD: can change a user's password
pub const CHANGE_PASSWORD: i64 = 4;
/// Authenticator::RESET_PASSWORD: can reset a user's password
pub const RESET_PASSWORD: i64 = 8;
/// Authenticator::CMS_LOGIN: can be used in the CMS re-login form
pub const CMS_LOGIN: i64 = 16;
/// Authenticator::CHECK_PASSWORD: can check a password without logging in
pub const CHECK_PASSWORD: i64 = 32;

/// A request handler returned by get*Handler()
pub enum Handler {
    /// `getLoginHandler()`
    Login(LoginHandler),
    /// `getLogoutHandler()`
    Logout(LogoutHandler),
    /// `getChangePasswordHandler()`
    ChangePassword(ChangePasswordHandler),
    /// `getLostPasswordHandler()`
    LostPassword(LostPasswordHandler),
}

/// `Handler::create($link, $this)`: the handler and the URL it is linked from
pub struct HandlerWithLink {
    /// The link of the handler.
    pub link: String,
    /// The handler.
    pub handler: Handler,
}

/// `Authenticator`: an authentication method and its handlers.
pub trait Authenticator {
    /// supportedServices(): bitmask of LOGIN, LOGOUT, …
    fn supported_services(&self) -> i64;
    /// getLoginHandler($link)
    fn get_login_handler(&self, link: &str) -> Option<HandlerWithLink>;
    /// getLogOutHandler($link)
    fn get_log_out_handler(&self, link: &str) -> Option<HandlerWithLink>;
    /// getChangePasswordHandler($link)
    fn get_change_password_handler(&self, link: &str) -> Option<HandlerWithLink>;
    /// getLostPasswordHandler($link)
    fn get_lost_password_handler(&self, link: &str) -> Option<HandlerWithLink>;
    /// authenticate(array $data, HTTPRequest $request, ?ValidationResult &$result = null): the
    /// member, or None with the reason in $result
    fn authenticate(&self, ds: &DataStore, data: &HashMap<String, String>, request: &HttpRequest, result: &mut ValidationResult) -> Option<Member>;
    /// checkPassword(Member $member, $password, ?ValidationResult &$result = null)
    fn check_password(&self, ds: &DataStore, member: &Member, password: &str, result: &mut ValidationResult);
}
