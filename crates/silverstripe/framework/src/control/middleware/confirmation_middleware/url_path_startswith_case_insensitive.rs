//! SilverStripe\Control\Middleware\ConfirmationMiddleware\UrlPathStartswithCaseInsensitive – URLs
//! below a path, in any letter case

use super::path_aware::normalise_path;
use super::url_path_startswith::UrlPathStartswith;
use super::{Bypass, Rule};
use crate::control::middleware::request_url;
use crate::control::request::HttpRequest;
use crate::security::confirmation::item::Item;
use crate::view::i18n::Translator;

/// PHP class name of `UrlPathStartswithCaseInsensitive` (translation keys).
pub const CLASS: &str = "SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\UrlPathStartswithCaseInsensitive";

/// `ConfirmationMiddleware\UrlPathStartswithCaseInsensitive`: matches URLs below a path, ignoring case.
pub struct UrlPathStartswithCaseInsensitive {
    parent: UrlPathStartswith,
}

impl UrlPathStartswithCaseInsensitive {
    /// `__construct($path)`: the path is normalised.
    pub fn new(path: &str) -> Self {
        UrlPathStartswithCaseInsensitive { parent: UrlPathStartswith::new(path) }
    }

    /// `getPath()`.
    pub fn get_path(&self) -> &str {
        self.parent.get_path()
    }

    /// checkPath(): mb_strcut() of the path to the pattern's byte length, then mb_stripos() === 0
    fn check_path(&self, path: &str) -> bool {
        let pattern = self.get_path();
        let path = normalise_path(path);
        let mut end = pattern.len().min(path.len());
        while !path.is_char_boundary(end) {
            end -= 1;
        }
        path[..end].to_lowercase().starts_with(&pattern.to_lowercase())
    }
}

impl Bypass for UrlPathStartswithCaseInsensitive {
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        self.check_path(&request_url(request))
    }
}

impl Rule for UrlPathStartswithCaseInsensitive {
    /// UrlPathStartswith::getRequestConfirmationItem() with this checkPath() and class in the token
    fn get_request_confirmation_item(&self, request: &HttpRequest, t: &Translator) -> Option<Item> {
        if !self.check_path(&request_url(request)) {
            return None;
        }
        self.parent.confirmation_item_as(CLASS, request, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_prefix() {
        let r = UrlPathStartswithCaseInsensitive::new("dev/build");
        assert!(r.check_path("DEV/Build/x"));
        assert!(r.check_path("dev/build"));
        assert!(!r.check_path("dev/buil"));
        assert!(!r.check_path("dev/tasks"));
    }
}
