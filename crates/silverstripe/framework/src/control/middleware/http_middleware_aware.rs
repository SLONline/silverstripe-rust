//! `SilverStripe\Control\Middleware\HTTPMiddlewareAware` – a list of middlewares run around a
//! handler (Director, RequestHandlerMiddlewareAdapter).

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;

#[derive(Default)]
/// `SilverStripe\Control\Middleware\HTTPMiddlewareAware`: a list of middlewares run around a handler.
pub struct HTTPMiddlewareAware {
    middlewares: Vec<Box<dyn HTTPMiddleware>>,
}

impl HTTPMiddlewareAware {
    /// getMiddlewares()
    pub fn get_middlewares(&self) -> &[Box<dyn HTTPMiddleware>] {
        &self.middlewares
    }

    /// setMiddlewares($middlewares): nulls (unset yml entries) are left out
    pub fn set_middlewares(&mut self, middlewares: Vec<Option<Box<dyn HTTPMiddleware>>>) -> &mut Self {
        self.middlewares = middlewares.into_iter().flatten().collect();
        self
    }

    /// addMiddleware(HTTPMiddleware $middleware)
    pub fn add_middleware(&mut self, middleware: Box<dyn HTTPMiddleware>) -> &mut Self {
        self.middlewares.push(middleware);
        self
    }

    /// callMiddleware(HTTPRequest $request, callable $last): the first middleware is the outermost
    pub fn call_middleware(&mut self, request: &mut HTTPRequest, last: &mut Delegate) -> HTTPResponse {
        fn call(middlewares: &mut [Box<dyn HTTPMiddleware>], request: &mut HTTPRequest, last: &mut Delegate) -> HTTPResponse {
            match middlewares.split_first_mut() {
                None => last(request),
                Some((middleware, rest)) => middleware.process(request, &mut |r: &mut HTTPRequest| call(rest, r, last)),
            }
        }
        call(&mut self.middlewares, request, last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_serialize::PhpValue;

    struct Tag(&'static str);

    impl HTTPMiddleware for Tag {
        fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
            request.add_header("x-order", &format!("{}{}", request.get_header("x-order").unwrap_or(""), self.0));
            let mut r = delegate(request);
            let body = format!("{}{}", r.get_body().unwrap_or(""), self.0);
            r.set_body(Some(&body));
            r
        }
    }

    #[test]
    fn outermost_first() {
        let mut m = HTTPMiddlewareAware::default();
        m.set_middlewares(vec![Some(Box::new(Tag("a"))), None, Some(Box::new(Tag("b")))]);
        let mut req = HTTPRequest::new("GET", "x", PhpValue::arr(), PhpValue::arr(), None);
        let r = m.call_middleware(&mut req, &mut |r: &mut HTTPRequest| HTTPResponse::create(r.get_header("x-order").unwrap_or("")));
        assert_eq!(r.get_body(), Some("abba"));
    }
}
