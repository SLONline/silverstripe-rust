//! `SilverStripe\Control\Middleware\RequestHandlerMiddlewareAdapter` – a RequestHandler that runs
//! middlewares around another handler.

use super::http_middleware_aware::HTTPMiddlewareAware;
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use crate::control::http_response_exception::HTTPResponseException;
use crate::control::request_handler::{ActionError, HandlerResult, MethodInfo, RequestHandler, RequestHandlerState};

/// PHP class name of `RequestHandlerMiddlewareAdapter`.
pub const CLASS: &str = "SilverStripe\\Control\\Middleware\\RequestHandlerMiddlewareAdapter";

/// `SilverStripe\Control\Middleware\RequestHandlerMiddlewareAdapter`.
pub struct RequestHandlerMiddlewareAdapter {
    state: RequestHandlerState,
    request_handler: Option<Box<dyn RequestHandler>>,
    /// The middlewares run around the handler.
    pub middleware: HTTPMiddlewareAware,
}

impl RequestHandlerMiddlewareAdapter {
    /// __construct(?RequestHandler $handler = null)
    pub fn new(handler: Option<Box<dyn RequestHandler>>) -> RequestHandlerMiddlewareAdapter {
        RequestHandlerMiddlewareAdapter { state: RequestHandlerState::default(), request_handler: handler, middleware: HTTPMiddlewareAware::default() }
    }

    /// getRequestHandler()
    pub fn get_request_handler(&mut self) -> Option<&mut Box<dyn RequestHandler>> {
        self.request_handler.as_mut()
    }

    /// setRequestHandler(RequestHandler $requestHandler)
    pub fn set_request_handler(&mut self, request_handler: Box<dyn RequestHandler>) -> &mut Self {
        self.request_handler = Some(request_handler);
        self
    }
}

/// The response of a handler's result inside the middleware chain
fn as_response(result: Result<HandlerResult, HTTPResponseException>) -> HTTPResponse {
    match result {
        Ok(HandlerResult::Response(r)) => r,
        Ok(HandlerResult::Value(v)) => HTTPResponse::create(&v),
        Ok(_) => HTTPResponse::new(None, None, None, None).unwrap(),
        Err(e) => e.into_response(),
    }
}

impl RequestHandler for RequestHandlerMiddlewareAdapter {
    fn class_name(&self) -> String {
        CLASS.into()
    }
    fn state(&self) -> &RequestHandlerState {
        &self.state
    }
    fn state_mut(&mut self) -> &mut RequestHandlerState {
        &mut self.state
    }
    fn method_lookup(&self, _name: &str) -> Vec<MethodInfo> {
        vec![]
    }
    fn call_action(&mut self, _action: &str, _request: &mut HTTPRequest) -> Result<HandlerResult, ActionError> {
        Ok(HandlerResult::Null)
    }
    fn permission_check(&self, _code: &str) -> bool {
        false
    }

    /// Link($action = null): the wrapped handler's
    fn link(&self, action: Option<&str>) -> Option<String> {
        self.request_handler.as_ref().and_then(|h| h.link(action))
    }

    /// handleRequest(HTTPRequest $request): the middlewares around the handler's handleRequest()
    fn handle_request(&mut self, request: &mut HTTPRequest) -> Result<HandlerResult, HTTPResponseException> {
        let mut middleware = std::mem::take(&mut self.middleware);
        let response = middleware.call_middleware(request, &mut |r: &mut HTTPRequest| {
            self.state.request = r.clone();
            match self.request_handler.as_mut() {
                Some(h) => as_response(h.handle_request(r)),
                None => HTTPResponse::new(None, None, None, None).unwrap(),
            }
        });
        self.middleware = middleware;
        Ok(HandlerResult::Response(response))
    }
}
