//! `SilverStripe\Security\MemberAuthenticator\SessionAuthenticationHandler` – the member ID in the
//! session (`loggedInAs`).

use crate::control::session::Session;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::Member;

/// `SessionAuthenticationHandler`: keeps the logged-in member ID in the session.
pub struct SessionAuthenticationHandler;

impl SessionAuthenticationHandler {
    /// getSessionVariable(): the SessionVariable property of the Injector service (`loggedInAs`)
    pub fn get_session_variable() -> String {
        crate::core::injector::injector::Injector::inst()
            .get_service_property("SilverStripe\\Security\\MemberAuthenticator\\SessionAuthenticationHandler", "SessionVariable")
            .map(|v| v.to_php_string())
            .unwrap_or_default()
    }

    /// authenticateRequest(): the member of the started session's `loggedInAs`
    pub fn authenticate_request(store: &DataStore, session: &Session) -> Option<Member> {
        if !session.is_started() {
            return None;
        }
        let id = session.get_int(&Self::get_session_variable()).filter(|i| *i > 0)?;
        Member::by_id(store, id)
    }

    /// logIn(): a new session ID, then the member ID in the session
    pub fn log_in(session: &mut Session, member: &Member) {
        session.regenerate_session_id();
        session.set(&Self::get_session_variable(), PhpValue::Int(member.id));
    }

    /// logOut(): the session is destroyed
    pub fn log_out(session: &mut Session, request: &crate::control::request::HttpRequest) {
        session.destroy(true, Some(request));
    }
}
