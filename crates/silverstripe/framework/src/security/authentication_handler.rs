//! `SilverStripe\Security\AuthenticationHandler` (interface) – a handler of RequestAuthenticationHandler
//! (the core session and cookie handlers, and the ones modules register).

use crate::control::request::HttpRequest;
use crate::orm::DataStore;
use crate::security::request_authentication_handler::RequestAuthenticationHandler;
use crate::security::Member;

/// `AuthenticationHandler`: authenticates a request and logs members in / out.
pub trait AuthenticationHandler: Sync {
    /// authenticateRequest(): the member of the request, if this handler knows it
    fn authenticate_request(&self, _store: &DataStore, _req: &HttpRequest, _auth: &mut RequestAuthenticationHandler) -> Option<Member> {
        None
    }
    /// logIn()
    fn log_in(&self, _store: &DataStore, _member: &Member, _persistent: bool, _req: &HttpRequest, _auth: &mut RequestAuthenticationHandler) {}
    /// logOut()
    fn log_out(&self, _store: &DataStore, _req: &HttpRequest, _auth: &mut RequestAuthenticationHandler) {}
}
