//! `SilverStripe\Security\RequestAuthenticationHandler` – the IdentityStore of the request: its handlers
//! (the modules' ones before and after the core SessionAuthenticationHandler and
//! CookieAuthenticationHandler), the logged-in member and the session.

use std::rc::Rc;

use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::orm::DataStore;
use crate::security::authentication_handler::AuthenticationHandler;
use crate::security::member_authenticator::cookie_authentication_handler::CookieAuthenticationHandler;
use crate::security::member_authenticator::session_authentication_handler::SessionAuthenticationHandler;
use crate::security::Member;

#[derive(Clone, Copy, PartialEq)]
/// Where a registered authentication handler runs relative to the core handlers.
pub enum HandlerOrder {
    /// `Before: '#coreauthentication'`
    BeforeCore,
    /// `After: '#coreauthentication'`
    AfterCore,
}

static HANDLERS: std::sync::RwLock<Vec<(HandlerOrder, &'static dyn AuthenticationHandler)>> = std::sync::RwLock::new(Vec::new());

/// RequestAuthenticationHandler.handlers += handler
pub fn add_authentication_handler(order: HandlerOrder, handler: &'static dyn AuthenticationHandler) {
    HANDLERS.write().unwrap().push((order, handler));
}

fn handlers(order: HandlerOrder) -> Vec<&'static dyn AuthenticationHandler> {
    HANDLERS.read().unwrap().iter().filter(|(o, _)| *o == order).map(|(_, h)| *h).collect()
}

/// Request-wide authentication state: the member Security::getCurrentUser() returns and the session
pub struct RequestAuthenticationHandler {
    /// The member of the request (`Security::getCurrentUser()`).
    pub member: Option<Rc<Member>>,
    /// The request's session.
    pub session: Session,
}

impl RequestAuthenticationHandler {
    /// authenticateRequest(): the first handler that knows the member (the session's `loggedInAs`, then
    /// the "keep me signed in" cookies)
    pub fn authenticate_request(store: &DataStore, req: &HttpRequest, mut session: Session) -> RequestAuthenticationHandler {
        // SessionMiddleware started the session before (an invalid ID ended the request there)
        let _ = session.init(req);
        let mut auth = RequestAuthenticationHandler { member: None, session };
        for h in handlers(HandlerOrder::BeforeCore) {
            if auth.member.is_none() {
                auth.member = h.authenticate_request(store, req, &mut auth).map(Rc::new);
            }
        }
        if auth.member.is_none() {
            auth.member = SessionAuthenticationHandler::authenticate_request(store, &auth.session).map(Rc::new);
        }
        if auth.member.is_none() {
            auth.member = CookieAuthenticationHandler::authenticate_into_session(store, req, &mut auth.session).map(Rc::new);
        }
        for h in handlers(HandlerOrder::AfterCore) {
            if auth.member.is_none() {
                auth.member = h.authenticate_request(store, req, &mut auth).map(Rc::new);
            }
        }
        auth
    }

    /// AuthenticationMiddleware::process(): authenticateRequest() and the middlewares after it
    pub fn authenticate(store: &DataStore, req: &HttpRequest, session: Session) -> RequestAuthenticationHandler {
        crate::security::authentication_middleware::AuthenticationMiddleware::process(store, req, session)
    }

    /// logIn($member, $persistent): the handlers in their order
    pub fn log_in(&mut self, store: &DataStore, member: Member, persistent: bool, req: &HttpRequest) {
        for h in handlers(HandlerOrder::BeforeCore) {
            h.log_in(store, &member, persistent, req, self);
        }
        SessionAuthenticationHandler::log_in(&mut self.session, &member);
        CookieAuthenticationHandler::log_in(store, &member, persistent, req, &mut self.session);
        for h in handlers(HandlerOrder::AfterCore) {
            h.log_in(store, &member, persistent, req, self);
        }
        // Security::setCurrentUser(), then Member::afterMemberLoggedIn()
        member.after_member_logged_in(store);
        self.member = Some(Rc::new(member));
    }

    /// logOut(): the handlers in their order
    pub fn log_out(&mut self, store: &DataStore, req: &HttpRequest) {
        for h in handlers(HandlerOrder::BeforeCore) {
            h.log_out(store, req, self);
        }
        SessionAuthenticationHandler::log_out(&mut self.session, req);
        CookieAuthenticationHandler::log_out(store, self.member.as_deref(), req, &mut self.session);
        for h in handlers(HandlerOrder::AfterCore) {
            h.log_out(store, req, self);
        }
        self.member = None;
    }
}

impl crate::security::identity_store::IdentityStore for RequestAuthenticationHandler {
    fn log_in(&mut self, ds: &DataStore, member: Member, persistent: bool, request: &HttpRequest) {
        RequestAuthenticationHandler::log_in(self, ds, member, persistent, request)
    }

    fn log_out(&mut self, ds: &DataStore, request: &HttpRequest) {
        RequestAuthenticationHandler::log_out(self, ds, request)
    }
}
