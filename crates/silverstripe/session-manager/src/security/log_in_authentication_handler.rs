//! `SilverStripe\SessionManager\Security\LogInAuthenticationHandler`: registered after the core handlers;
//! logIn() finds or creates the LoginSession of the device and stores its ID in the session.

use std::cell::RefCell;

use framework::control::request::HttpRequest;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::remember::{self, RememberLoginHash};
use framework::security::{Auth, AuthenticationHandler, Member};

use crate::models::login_session::LoginSession;


/// `LogInAuthenticationHandler`.
pub struct LogInAuthenticationHandler;

/// The handler instance.
pub static INSTANCE: LogInAuthenticationHandler = LogInAuthenticationHandler;

thread_local! {
    /// `$this->rememberLoginHash` of the (per-request) singleton
    static REMEMBER_LOGIN_HASH: RefCell<Option<RememberLoginHash>> = const { RefCell::new(None) };
}

impl LogInAuthenticationHandler {
    /// getSessionVariable()
    pub fn get_session_variable() -> String {
        framework::core::injector::injector::Injector::inst()
            .get_service_property("SilverStripe\\SessionManager\\Security\\LogInAuthenticationHandler", "SessionVariable")
            .map(|v| v.to_php_string())
            .unwrap_or_default()
    }

    /// getRememberLoginHash() (taken: the singleton lives for one request)
    pub fn take_remember_login_hash() -> Option<RememberLoginHash> {
        REMEMBER_LOGIN_HASH.with(|h| h.borrow_mut().take())
    }

    /// setRememberLoginHash()
    pub fn set_remember_login_hash(hash: &RememberLoginHash) {
        let copy = RememberLoginHash { id: hash.id, device_id: hash.device_id.clone(), login_session_id: hash.login_session_id, token: String::new() };
        REMEMBER_LOGIN_HASH.with(|h| *h.borrow_mut() = Some(copy));
    }
}

impl AuthenticationHandler for LogInAuthenticationHandler {
    /// authenticateRequest(): noop
    fn authenticate_request(&self, _store: &DataStore, _req: &HttpRequest, _auth: &mut Auth) -> Option<Member> {
        None
    }

    /// logIn(): the persistent LoginSession of this device or a new one; LastAccessed updated; linked to the
    /// RememberLoginHash of a persistent login; its ID goes to the session (read by LoginSessionMiddleware)
    fn log_in(&self, store: &DataStore, member: &Member, persistent: bool, req: &HttpRequest, auth: &mut Auth) {
        let hash = Self::take_remember_login_hash();
        let login_session = match LoginSession::find(store, member, req) {
            Some(s) => Some(s),
            None => LoginSession::generate(store, member, persistent, req),
        };
        let Some(mut login_session) = login_session else { return };
        login_session.update_last_accessed(store, Some(req));
        if persistent {
            if let Some(h) = hash {
                remember::link_login_session(store, h.id, login_session.id);
            }
        }
        auth.session.set(&Self::get_session_variable(), PhpValue::Int(login_session.id));
        crate::models::login_session::set_request_login_session_id(login_session.id);
    }

    /// logOut(): noop
    fn log_out(&self, _store: &DataStore, _req: &HttpRequest, _auth: &mut Auth) {}
}
