//! `SilverStripe\SessionManager\Security\LogOutAuthenticationHandler`: registered before the core handlers;
//! logOut() deletes the LoginSession of the request (when the current member may) and clears the session variable.

use framework::control::request::HttpRequest;
use framework::orm::DataStore;
use framework::security::{Auth, AuthenticationHandler, Member};

use crate::models::login_session::LoginSession;
use crate::security::log_in_authentication_handler::LogInAuthenticationHandler;

/// `LogOutAuthenticationHandler`.
pub struct LogOutAuthenticationHandler;

/// The handler instance.
pub static INSTANCE: LogOutAuthenticationHandler = LogOutAuthenticationHandler;

impl AuthenticationHandler for LogOutAuthenticationHandler {
    /// authenticateRequest(): noop
    fn authenticate_request(&self, _store: &DataStore, _req: &HttpRequest, _auth: &mut Auth) -> Option<Member> {
        None
    }

    /// logIn(): noop
    fn log_in(&self, _store: &DataStore, _member: &Member, _persistent: bool, _req: &HttpRequest, _auth: &mut Auth) {}

    fn log_out(&self, store: &DataStore, _req: &HttpRequest, auth: &mut Auth) {
        let var = LogInAuthenticationHandler::get_session_variable();
        let member = auth.member.clone();
        // Only query when there is an ID
        if let Some(id) = auth.session.get_int(&var).filter(|i| *i != 0) {
            if let Some(login_session) = LoginSession::by_id(store, id) {
                if login_session.can_delete(member.as_deref()) {
                    login_session.delete(store);
                }
            }
        }
        auth.session.clear(&var);
        crate::models::login_session::set_request_login_session_id(0);
    }
}
