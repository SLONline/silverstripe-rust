//! `SilverStripe\Security\IdentityStore` (interface) – where the logged in member is kept for the
//! following requests (RequestAuthenticationHandler over the session and cookie handlers).

use crate::control::request::HttpRequest;
use crate::orm::DataStore;
use crate::security::Member;

/// `IdentityStore`: logs a member in or out for a request.
pub trait IdentityStore {
    /// logIn(Member $member, $persistent = false, ?HTTPRequest $request = null)
    fn log_in(&mut self, ds: &DataStore, member: Member, persistent: bool, request: &HttpRequest);
    /// logOut(?HTTPRequest $request = null)
    fn log_out(&mut self, ds: &DataStore, request: &HttpRequest);
}
