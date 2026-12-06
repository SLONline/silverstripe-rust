//! `SilverStripe\Control\Middleware\SessionMiddleware` – starts the request's session before the
//! handling and saves it afterwards.

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;

#[derive(Default)]
/// `SilverStripe\Control\Middleware\SessionMiddleware`.
pub struct SessionMiddleware;

impl HTTPMiddleware for SessionMiddleware {
    /// process(): init(), the delegate, then save() (also when the handling failed)
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        if let Ok(session) = request.get_session() {
            // an exception of init() (an invalid session ID): the uncaught error is a server error
            if session.borrow_mut().init(&*request).is_err() {
                let mut response = HTTPResponse::create("");
                let _ = response.set_status_code(500, None);
                return response;
            }
        }
        // Save session data, even if the handling panicked
        struct Save(HTTPRequest);
        impl Drop for Save {
            fn drop(&mut self) {
                if let Ok(session) = self.0.get_session() {
                    session.borrow_mut().save(&self.0);
                }
            }
        }
        let _save = Save(request.clone());
        delegate(request)
    }
}
