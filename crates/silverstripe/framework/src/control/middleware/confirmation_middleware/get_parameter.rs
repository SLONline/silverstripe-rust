//! SilverStripe\Control\Middleware\ConfirmationMiddleware\GetParameter – requests with a GET
//! parameter (e.g. `?flush`)

use super::{Bypass, Rule};
use crate::control::middleware::request_url;
use crate::control::request::HttpRequest;
use crate::php_serialize::PhpValue;
use crate::security::confirmation::item::Item;
use crate::view::i18n::Translator;

/// PHP class name of `GetParameter` (translation keys).
pub const CLASS: &str = "SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\GetParameter";

#[derive(Clone, Debug)]
/// `ConfirmationMiddleware\GetParameter`: matches requests that have a given GET parameter.
pub struct GetParameter {
    name: String,
}

impl GetParameter {
    /// __construct($name)
    pub fn new(name: &str) -> GetParameter {
        GetParameter { name: name.to_string() }
    }

    /// getName()
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// setName($name)
    pub fn set_name(&mut self, name: &str) -> &mut Self {
        self.name = name.to_string();
        self
    }

    /// buildConfirmationItem($token, $value)
    fn build_confirmation_item(&self, token: &str, value: &str, t: &Translator) -> Item {
        Item::new(token, &t.t(&format!("{CLASS}.CONFIRMATION_NAME"), "\"{key}\" GET parameter", &[("key", self.name.clone())]), &format!("{} = \"{value}\"", self.name))
    }

    /// generateToken($path, $value)
    fn generate_token(&self, path: &str, value: &str) -> String {
        format!("{CLASS}::{path}?{}={value}", self.name)
    }

    /// checkRequestHasParameter(): array_key_exists() in the GET variables
    fn check_request_has_parameter(&self, request: &HttpRequest) -> bool {
        request.get_vars_array().get(&self.name).is_some()
    }
}

impl Bypass for GetParameter {
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        self.check_request_has_parameter(request)
    }
}

impl Rule for GetParameter {
    fn get_request_confirmation_item(&self, request: &HttpRequest, t: &Translator) -> Option<Item> {
        if !self.check_request_has_parameter(request) {
            return None;
        }
        let path = request_url(request);
        // sprintf('%s') of the value (an array is "Array")
        let value = match request.get_vars_array().get(&self.name) {
            Some(PhpValue::Array(_)) => "Array".to_string(),
            Some(v) => v.to_php_string(),
            None => String::new(),
        };
        let token = self.generate_token(&path, &value);
        Some(self.build_confirmation_item(&token, &value, t))
    }
}
