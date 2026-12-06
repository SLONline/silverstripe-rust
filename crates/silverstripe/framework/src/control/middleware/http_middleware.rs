//! `SilverStripe\Control\Middleware\HTTPMiddleware` – a step around the request handling: it may
//! answer itself or call `$delegate` for the next step and change its response.

use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;

/// `callable $delegate`: the rest of the chain
pub type Delegate<'a> = dyn FnMut(&mut HTTPRequest) -> HTTPResponse + 'a;

/// `SilverStripe\Control\Middleware\HTTPMiddleware`.
pub trait HTTPMiddleware {
    /// process(HTTPRequest $request, callable $delegate)
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse;
}
