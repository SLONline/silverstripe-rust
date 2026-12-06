//! SilverStripe\Control\Middleware\RateLimitMiddleware – limits the requests of a member (or an IP
//! address) per host: `MaxAttempts` in `Decay` minutes, then 429

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use crate::core::cache::rate_limiter::RateLimiter;
use md5::{Digest, Md5};

/// `SilverStripe\Control\Middleware\RateLimitMiddleware`.
pub struct RateLimitMiddleware {
    extra_key: Option<String>,
    max_attempts: i64,
    decay: i64,
    rate_limiter: Option<RateLimiter>,
    excluded_url_patterns: Vec<String>,
    /// Security::getCurrentUser()->ID of this request
    pub current_user_id: Option<i64>,
}

impl Default for RateLimitMiddleware {
    fn default() -> Self {
        RateLimitMiddleware { extra_key: None, max_attempts: 10, decay: 1, rate_limiter: None, excluded_url_patterns: vec![], current_user_id: None }
    }
}

/// preg_match() of a delimited pattern: None for an invalid one (preg_match() returning false)
fn preg_match(pattern: &str, subject: &str) -> Option<bool> {
    let delim = pattern.chars().next().filter(|c| !c.is_alphanumeric() && *c != '\\' && !c.is_whitespace())?;
    let end = match delim {
        '(' => ')',
        '{' => '}',
        '[' => ']',
        '<' => '>',
        c => c,
    };
    let close = pattern.rfind(end).filter(|&i| i > 0)?;
    let body = &pattern[delim.len_utf8()..close];
    let flags = &pattern[close + end.len_utf8()..];
    if flags.chars().any(|c| !"imsxuUD".contains(c)) {
        return None;
    }
    let inline: String = flags.chars().filter(|c| "imsxU".contains(*c)).collect();
    let re = if inline.is_empty() { body.to_string() } else { format!("(?{inline}){body}") };
    regex::Regex::new(&re).ok().map(|re| re.is_match(subject))
}

impl RateLimitMiddleware {
    /// Injector service `name` (e.g. SecurityRateLimitMiddleware) with its properties
    pub fn from_service(name: &str) -> Self {
        let mut m = Self::default();
        let injector = crate::core::injector::injector::Injector::inst();
        let prop = |p: &str| injector.get_service_property(name, p);
        if let Some(v) = prop("ExtraKey") {
            m.extra_key = (!v.is_null()).then(|| v.to_php_string());
        }
        if let Some(v) = prop("MaxAttempts") {
            m.max_attempts = v.to_php_string().parse().unwrap_or(0);
        }
        if let Some(v) = prop("Decay") {
            m.decay = v.to_php_string().parse().unwrap_or(0);
        }
        if let Some(v) = prop("ExcludedURLPatterns") {
            let patterns = v.as_array().map(|a| a.iter().map(|(_, v)| v.to_php_string()).collect()).unwrap_or_default();
            let _ = m.set_excluded_url_patterns(patterns);
        }
        m
    }

    /// process() before `$delegate`: the limiter of the request, and whether the request goes on
    pub fn before(&mut self, request: &HTTPRequest) -> (RateLimiter, bool) {
        let mut limiter = self.rate_limiter.take().unwrap_or_else(|| RateLimiter::new(&self.get_key_from_request(request), self.get_max_attempts(), self.get_decay()));
        let go_on = if self.should_bypass_rate_limit(request) {
            true
        } else if limiter.can_access() {
            limiter.hit();
            true
        } else {
            false
        };
        (limiter, go_on)
    }

    /// getKeyFromRequest($request)
    pub fn get_key_from_request(&self, request: &HTTPRequest) -> String {
        let mut key = match self.get_extra_key().filter(|k| !k.is_empty() && *k != "0") {
            Some(k) => format!("{k}-"),
            None => String::new(),
        };
        key.push_str(request.get_host().unwrap_or(""));
        key.push('-');
        match self.current_user_id {
            Some(id) => key.push_str(&id.to_string()),
            None => key.push_str(request.get_ip().unwrap_or("")),
        }
        Md5::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// getErrorHTTPResponse()
    pub fn get_error_http_response() -> HTTPResponse {
        let mut r = HTTPResponse::create("<h1>429 - Too many requests</h1>");
        r.set_status_code(429, None).expect("429 is a known status");
        r
    }

    /// addHeadersToResponse($response, $limiter)
    pub fn add_headers_to_response(response: &mut HTTPResponse, limiter: &mut RateLimiter) {
        response.add_header("X-RateLimit-Limit", &limiter.get_max_attempts().to_string());
        let remaining = limiter.get_num_attempts_remaining();
        response.add_header("X-RateLimit-Remaining", &remaining.to_string());
        let ttl = limiter.get_time_to_reset();
        response.add_header("X-RateLimit-Reset", &(chrono::Utc::now().timestamp() + ttl).to_string());
        if remaining <= 0 {
            response.add_header("Retry-After", &ttl.to_string());
        }
    }

    /// `setExtraKey()`.
    pub fn set_extra_key(&mut self, key: Option<&str>) -> &mut Self {
        self.extra_key = key.map(str::to_string);
        self
    }

    /// `getExtraKey()`.
    pub fn get_extra_key(&self) -> Option<&str> {
        self.extra_key.as_deref()
    }

    /// `setMaxAttempts()`.
    pub fn set_max_attempts(&mut self, max_attempts: i64) -> &mut Self {
        self.max_attempts = max_attempts;
        self
    }

    /// `getMaxAttempts()`.
    pub fn get_max_attempts(&self) -> i64 {
        self.max_attempts
    }

    /// `setDecay()`: the decay in minutes.
    pub fn set_decay(&mut self, decay: i64) -> &mut Self {
        self.decay = decay;
        self
    }

    /// `getDecay()`.
    pub fn get_decay(&self) -> i64 {
        self.decay
    }

    /// `setRateLimiter()`.
    pub fn set_rate_limiter(&mut self, rate_limiter: Option<RateLimiter>) -> &mut Self {
        self.rate_limiter = rate_limiter;
        self
    }

    /// `getRateLimiter()`.
    pub fn get_rate_limiter(&self) -> Option<&RateLimiter> {
        self.rate_limiter.as_ref()
    }

    /// setExcludedURLPatterns($patterns): InvalidArgumentException for an invalid regex
    pub fn set_excluded_url_patterns(&mut self, patterns: Vec<String>) -> Result<&mut Self, String> {
        for pattern in &patterns {
            if preg_match(pattern, "").is_none() {
                return Err(format!("RateLimitMiddleware.ExcludedURLPatterns contains an invalid regex pattern: {pattern}"));
            }
        }
        self.excluded_url_patterns = patterns;
        Ok(self)
    }

    /// `getExcludedURLPatterns()`.
    pub fn get_excluded_url_patterns(&self) -> &[String] {
        &self.excluded_url_patterns
    }

    /// shouldBypassRateLimit($request)
    fn should_bypass_rate_limit(&self, request: &HTTPRequest) -> bool {
        let url = request.get_url(false);
        self.get_excluded_url_patterns().iter().any(|p| preg_match(p, &url) == Some(true))
    }
}

impl HTTPMiddleware for RateLimitMiddleware {
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        let (mut limiter, go_on) = self.before(request);
        let mut response = if go_on { delegate(request) } else { Self::get_error_http_response() };
        Self::add_headers_to_response(&mut response, &mut limiter);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn limits_and_excludes() {
        let mut r = HTTPRequest::new("GET", "Security/login", crate::php_serialize::PhpValue::arr(), crate::php_serialize::PhpValue::arr(), None);
        r.add_header("Host", "h.test");
        let mut m = RateLimitMiddleware::default();
        m.set_max_attempts(1).set_extra_key(Some("Security"));
        assert_eq!(m.get_key_from_request(&r).len(), 32);
        let cache: crate::control::rate_limit::SharedCache = Arc::new(crate::control::rate_limit::RateLimiter::default());
        let mut calls = 0;
        for expect in [200, 429] {
            let mut l = RateLimiter::new("x", 1, 1);
            l.set_cache(cache.clone());
            m.set_rate_limiter(Some(l));
            let res = m.process(&mut r, &mut |_| {
                calls += 1;
                HTTPResponse::create("ok")
            });
            assert_eq!(res.get_status_code(), expect);
        }
        assert_eq!(calls, 1);
        assert!(m.set_excluded_url_patterns(vec!["/[/".into()]).is_err());
        m.set_excluded_url_patterns(vec!["#^security/#i".into()]).unwrap();
        assert!(m.should_bypass_rate_limit(&r));
    }
}
