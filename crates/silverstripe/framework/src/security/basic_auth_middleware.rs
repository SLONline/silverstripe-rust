//! `SilverStripe\Security\BasicAuthMiddleware` – requires HTTP Basic authentication for the URLs
//! matching its patterns, otherwise when BasicAuth::protect_site_if_necessary() asks for it.

use super::basic_auth::{BasicAuth, entire_site_protected_message};
use crate::control::request::HttpRequest;
use crate::control::Response;
use crate::orm::DataStore;

/// The result of a URL pattern: Explicit(None) = `true`, Explicit(Some(code)) = a permission code,
/// Skip = `false` (opt out)
#[derive(Clone, Debug)]
pub enum UrlPatternResult {
    /// `true` (None) or a permission code (Some) required for the matching URLs.
    Explicit(Option<String>),
    /// `false`: no Basic authentication for the matching URLs.
    Skip,
}

#[derive(Default)]
/// `BasicAuthMiddleware`: requires HTTP Basic authentication per URL pattern.
pub struct BasicAuthMiddleware {
    /// BasicAuthMiddleware.URLPatterns (empty in the framework config)
    pub url_patterns: Vec<(regex::Regex, UrlPatternResult)>,
}

impl BasicAuthMiddleware {
    /// process(): the 401 response that stops the request, None = pass on to the other middlewares
    pub fn process(&self, store: &DataStore, req: &HttpRequest) -> Option<Response> {
        let result = match self.check_matching_url(req) {
            Some(UrlPatternResult::Skip) => return None,
            Some(UrlPatternResult::Explicit(permission)) => {
                BasicAuth::require_login(store, req, None, &entire_site_protected_message(), permission.as_deref(), false).map(|_| ())
            }
            // Null implies fall back to default behaviour
            None => BasicAuth::protect_site_if_necessary(store, req),
        };
        result.err()
    }

    /// checkMatchingURL(): the result of the first pattern matching `$request->getURL(true)`
    fn check_matching_url(&self, req: &HttpRequest) -> Option<UrlPatternResult> {
        if self.url_patterns.is_empty() {
            return None;
        }
        let mut url = req.path.trim_start_matches('/').to_string();
        if let Some(q) = req.query.as_deref().filter(|q| !q.is_empty()) {
            url = format!("{url}?{q}");
        }
        self.url_patterns.iter().find(|(p, _)| p.is_match(&url)).map(|(_, r)| r.clone())
    }
}
