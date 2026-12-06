//! SilverStripe\Control\Middleware\ConfirmationMiddleware\Url – one URL, optionally for some HTTP methods
//! and with exactly the given GET parameters

use super::path_aware::normalise_path;
use super::{Bypass, Rule};
use crate::control::middleware::{request_url, request_url_with_query};
use crate::control::request::HttpRequest;
use crate::security::confirmation::item::Item;
use crate::view::i18n::Translator;

/// PHP class name of `Url` (translation keys).
pub const URL: &str = "SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\Url";

/// `ConfirmationMiddleware\Url`: matches one URL, optionally limited to HTTP methods and GET parameters.
pub struct Url {
    path: String,
    /// HttpMethodBypass methods (upper case)
    http_methods: Vec<String>,
    /// GET parameters (a `None` value: present with any value)
    params: Option<Vec<(String, Option<String>)>>,
}

impl Url {
    /// `__construct($path, $httpMethods, $params)`: the path is normalised and the methods upper-cased.
    pub fn new(path: &str, http_methods: &[&str], params: Option<Vec<(String, Option<String>)>>) -> Self {
        Url { path: normalise_path(path), http_methods: http_methods.iter().map(|m| m.to_uppercase()).collect(), params }
    }

    /// Url::checkRequest()
    pub fn check_request(&self, request: &HttpRequest) -> bool {
        if !self.http_methods.is_empty() && !self.http_methods.contains(&request.method.to_uppercase()) {
            return false;
        }
        if !self.check_path(&request_url(request)) {
            return false;
        }
        if let Some(params) = &self.params {
            let get_vars = request.get_vars();
            for (key, val) in params {
                let cmp = match val {
                    None => get_vars.iter().any(|(k, _)| k == key),
                    Some(v) => get_vars.iter().any(|(k, gv)| k == key && gv == v),
                };
                if !cmp {
                    return false;
                }
            }
            if get_vars.iter().any(|(k, _)| !params.iter().any(|(pk, _)| pk == k)) {
                return false;
            }
        }
        true
    }

    /// Url::checkPath()
    fn check_path(&self, path: &str) -> bool {
        self.path == normalise_path(path)
    }
}

impl Bypass for Url {
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        self.check_request(request)
    }
}

impl Rule for Url {
    fn get_request_confirmation_item(&self, request: &HttpRequest, t: &Translator) -> Option<Item> {
        if !self.check_request(request) {
            return None;
        }
        let full_path = request_url_with_query(request);
        let token = format!("{URL}::{}|{full_path}", request.method.to_uppercase());
        Some(Item::new(
            &token,
            &t.t(&format!("{URL}.CONFIRMATION_NAME"), "URL is protected", &[]),
            &t.t(&format!("{URL}.CONFIRMATION_DESCRIPTION"), "The URL is: \"{url}\"", &[("url", full_path.clone())]),
        ))
    }
}
