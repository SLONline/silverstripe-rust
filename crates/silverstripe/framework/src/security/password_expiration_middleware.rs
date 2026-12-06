//! `SilverStripe\Security\PasswordExpirationMiddleware` – a member whose password has expired is
//! redirected to the change-password URL kept in the session (or `default_redirect`); without one
//! the member is not logged in for the request.

use crate::control::request::HttpRequest;
use crate::control::{join_links, Response};
use crate::php_serialize::PhpValue;
use crate::security::request_authentication_handler::RequestAuthenticationHandler;

/// PasswordExpirationMiddleware::SESSION_KEY_REDIRECT
pub const SESSION_KEY_REDIRECT: &str = "SilverStripe\\Security\\PasswordExpirationMiddleware.change password redirect";
/// PasswordExpirationMiddleware::SESSION_KEY_ALLOW_CURRENT_REQUEST
pub const SESSION_KEY_ALLOW_CURRENT_REQUEST: &str = "SilverStripe\\Security\\PasswordExpirationMiddleware.allow current request";
/// PasswordExpirationMiddleware.whitelisted_url_startswith (framework _config/security.yml)
pub fn whitelisted_url_startswith() -> Vec<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\PasswordExpirationMiddleware").get_strings("whitelisted_url_startswith")
}
/// PasswordExpirationMiddleware.default_redirect (framework _config/security.yml)
pub fn default_redirect() -> Option<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\PasswordExpirationMiddleware").get_string("default_redirect").filter(|s| !s.is_empty())
}
/// PasswordExpirationMiddleware.mimetypes_allowing_redirect
pub fn mimetypes_allowing_redirect() -> Vec<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\PasswordExpirationMiddleware").get_strings("mimetypes_allowing_redirect")
}

/// `PasswordExpirationMiddleware`: handles members with an expired password.
pub struct PasswordExpirationMiddleware;

impl PasswordExpirationMiddleware {
    /// process(): the redirect response, None = pass on (the current user may have been cleared)
    pub fn process(req: &HttpRequest, auth: &mut RequestAuthenticationHandler) -> Option<Response> {
        Self::check_for_expired_password(req, auth)
    }

    /// checkForExpiredPassword()
    fn check_for_expired_password(req: &HttpRequest, auth: &mut RequestAuthenticationHandler) -> Option<Response> {
        if auth.session.get(SESSION_KEY_ALLOW_CURRENT_REQUEST).is_some_and(|v| v.truthy()) {
            // allow the current request only
            auth.session.clear(SESSION_KEY_ALLOW_CURRENT_REQUEST);
            return None;
        }
        if auth.member.as_ref().is_some_and(|m| m.is_password_expired()) {
            return Self::handle_expired_password(req, auth);
        }
        None
    }

    /// handleExpiredPassword()
    fn handle_expired_password(req: &HttpRequest, auth: &mut RequestAuthenticationHandler) -> Option<Response> {
        let session_redirect = auth.session.get(SESSION_KEY_REDIRECT).filter(|v| v.truthy()).map(PhpValue::to_php_string);
        let redirect_url = session_redirect.or(default_redirect()).map(|u| Self::absolute_url(req, &u));
        let Some(redirect_url) = redirect_url else {
            // Security::setCurrentUser(null)
            auth.member = None;
            return None;
        };
        let mut current = req.path.trim_start_matches('/').to_string();
        if let Some(q) = req.query.as_deref().filter(|q| !q.is_empty()) {
            current = format!("{current}?{q}");
        }
        let current_url = Self::absolute_url(req, &current);
        if current_url == redirect_url {
            return None;
        }
        for pattern in whitelisted_url_startswith() {
            if current_url.starts_with(&Self::absolute_url(req, &pattern)) {
                return None;
            }
        }
        Self::redirect_or_forbid(req, auth, &redirect_url)
    }

    /// absoluteUrl(): absolute, without a trailing slash
    fn absolute_url(req: &HttpRequest, url: &str) -> String {
        let base = format!("{}://{}/", req.scheme(), req.host);
        let mut url = if url.contains("://") { url.to_string() } else { join_links(&[&base, url]) };
        if url.ends_with('/') {
            url.pop();
        }
        url
    }

    /// redirectOrForbid(): redirect when the Accept header allows it (or is missing)
    fn redirect_or_forbid(req: &HttpRequest, auth: &mut RequestAuthenticationHandler, redirect_url: &str) -> Option<Response> {
        let accept: Vec<String> = req
            .header("accept")
            .unwrap_or("")
            .split(',')
            .map(|t| t.split(';').next().unwrap_or("").trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        if accept.is_empty() || accept.iter().any(|t| mimetypes_allowing_redirect().contains(t)) {
            // HTTPResponse::redirect(); HTTPCacheControlMiddleware disables the cache of a redirect and
            // CanonicalURLMiddleware adds `Vary: X-Forwarded-Protocol`
            return Some(Response {
                status: 302,
                headers: vec![
                    ("cache-control", "no-cache, no-store, must-revalidate".into()),
                    ("content-type", "text/html; charset=utf-8".into()),
                    ("location", redirect_url.to_string()),
                    ("vary", "X-Forwarded-Protocol".into()),
                ],
                body: String::new(),
            });
        }
        auth.member = None;
        None
    }

    /// setRedirect()
    pub fn set_redirect(session: &mut crate::control::session::Session, url: &str) {
        session.set(SESSION_KEY_REDIRECT, PhpValue::str(url));
    }

    /// allowCurrentRequest()
    pub fn allow_current_request(session: &mut crate::control::session::Session) {
        session.set(SESSION_KEY_ALLOW_CURRENT_REQUEST, PhpValue::Bool(true));
    }
}
