//! SilverStripe\Control\Middleware\ConfirmationMiddleware\UrlPathStartswith – URLs below a path

use super::path_aware::normalise_path;
use super::{Bypass, Rule};
use crate::control::middleware::{request_url, request_url_with_query};
use crate::control::request::HttpRequest;
use crate::security::confirmation::item::Item;
use crate::view::i18n::Translator;

/// PHP class name of `UrlPathStartswith` (translation keys).
pub const URL_PATH_STARTSWITH: &str = "SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\UrlPathStartswith";

/// `ConfirmationMiddleware\UrlPathStartswith`: matches URLs below a path.
pub struct UrlPathStartswith {
    path: String,
}

impl UrlPathStartswith {
    /// `__construct($path)`: the path is normalised.
    pub fn new(path: &str) -> Self {
        UrlPathStartswith { path: normalise_path(path) }
    }

    /// `getPath()`.
    pub fn get_path(&self) -> &str {
        &self.path
    }

    /// UrlPathStartswith::buildConfirmationItem()
    fn build_confirmation_item(&self, token: &str, url: &str, t: &Translator) -> Item {
        Item::new(
            token,
            &t.t(&format!("{URL_PATH_STARTSWITH}.CONFIRMATION_NAME"), "URL begins with \"{path}\"", &[("path", self.path.clone())]),
            &t.t(&format!("{URL_PATH_STARTSWITH}.CONFIRMATION_DESCRIPTION"), "The complete URL is: \"{url}\"", &[("url", url.to_string())]),
        )
    }

    /// UrlPathStartswith::generateToken(): `static::class::path`
    fn generate_token(&self, path: &str) -> String {
        format!("{URL_PATH_STARTSWITH}::{path}")
    }

    /// getRequestConfirmationItem() of a subclass (`static::class` in the token)
    pub fn confirmation_item_as(&self, class: &str, request: &HttpRequest, t: &Translator) -> Option<Item> {
        let token = format!("{class}::{}", self.path);
        Some(self.build_confirmation_item(&token, &request_url_with_query(request), t))
    }

    /// UrlPathStartswith::checkPath()
    fn check_path(&self, path: &str) -> bool {
        normalise_path(path).starts_with(&self.path)
    }
}

impl Bypass for UrlPathStartswith {
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        self.check_path(&request_url(request))
    }
}

impl Rule for UrlPathStartswith {
    fn get_request_confirmation_item(&self, request: &HttpRequest, t: &Translator) -> Option<Item> {
        if !self.check_path(&request_url(request)) {
            return None;
        }
        let token = self.generate_token(&self.path);
        Some(self.build_confirmation_item(&token, &request_url_with_query(request), t))
    }
}
