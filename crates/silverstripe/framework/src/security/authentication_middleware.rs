//! `SilverStripe\Security\AuthenticationMiddleware` – authenticates the request
//! (RequestAuthenticationHandler::authenticateRequest()), then runs the middlewares modules add after
//! it (session-manager's LoginSessionMiddleware).

use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::orm::DataStore;
use crate::security::request_authentication_handler::RequestAuthenticationHandler;

/// An HTTPMiddleware a module adds after AuthenticationMiddleware (Director.Middlewares)
pub trait AuthenticatedMiddleware: Sync {
    fn process(&self, store: &DataStore, req: &HttpRequest, auth: &mut RequestAuthenticationHandler);
}

static MIDDLEWARES: std::sync::RwLock<Vec<&'static dyn AuthenticatedMiddleware>> = std::sync::RwLock::new(Vec::new());

/// Director.Middlewares += middleware
pub fn add_middleware(middleware: &'static dyn AuthenticatedMiddleware) {
    MIDDLEWARES.write().unwrap().push(middleware);
}

pub struct AuthenticationMiddleware;

impl AuthenticationMiddleware {
    /// process()
    pub fn process(store: &DataStore, req: &HttpRequest, session: Session) -> RequestAuthenticationHandler {
        let mut auth = RequestAuthenticationHandler::authenticate_request(store, req, session);
        let middlewares: Vec<&'static dyn AuthenticatedMiddleware> = MIDDLEWARES.read().unwrap().clone();
        for m in middlewares {
            m.process(store, req, &mut auth);
        }
        auth
    }
}
