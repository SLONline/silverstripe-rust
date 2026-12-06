//! SilverStripe\Control\Middleware\ConfirmationMiddleware\HttpMethodBypass – requests of the given
//! HTTP methods need no confirmation

use super::Bypass;
use crate::control::request::HttpRequest;

#[derive(Clone, Debug, Default)]
/// `ConfirmationMiddleware\HttpMethodBypass`: bypasses confirmation for the given HTTP methods.
pub struct HttpMethodBypass {
    methods: Vec<String>,
}

impl HttpMethodBypass {
    /// __construct(...$methods)
    pub fn new(methods: &[&str]) -> HttpMethodBypass {
        let mut b = HttpMethodBypass::default();
        b.add_methods(methods);
        b
    }

    /// getMethods()
    pub fn get_methods(&self) -> &[String] {
        &self.methods
    }

    /// addMethods(...$methods): upper-cased, empties left out, each once
    pub fn add_methods(&mut self, methods: &[&str]) -> &mut Self {
        for method in methods {
            let method = method.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{0B}']).to_uppercase();
            if !method.is_empty() && !self.methods.contains(&method) {
                self.methods.push(method);
            }
        }
        self
    }
}

impl Bypass for HttpMethodBypass {
    /// checkRequestForBypass(): the request's method is one of them
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        self.methods.contains(&request.http_method())
    }
}
