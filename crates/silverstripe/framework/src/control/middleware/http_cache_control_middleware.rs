//! SilverStripe\Control\Middleware\HTTPCacheControlMiddleware – the cache state of the response
//! (enabled, public, private, disabled), each with its Cache-Control directives; a state change is only
//! applied at an equal or higher forcing level. One instance per request (the Injector singleton).

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use ::config::collections::config_collection_interface::Exclude;
use ::config::value::ConfigValue;
use std::cell::RefCell;

/// PHP class name of `HTTPCacheControlMiddleware` (config lookups).
pub const CLASS: &str = "SilverStripe\\Control\\Middleware\\HTTPCacheControlMiddleware";

/// `HTTPCacheControlMiddleware::STATE_ENABLED`.
pub const STATE_ENABLED: &str = "enabled";
/// `HTTPCacheControlMiddleware::STATE_PUBLIC`.
pub const STATE_PUBLIC: &str = "public";
/// `HTTPCacheControlMiddleware::STATE_PRIVATE`.
pub const STATE_PRIVATE: &str = "private";
/// `HTTPCacheControlMiddleware::STATE_DISABLED`.
pub const STATE_DISABLED: &str = "disabled";

/// `HTTPCacheControlMiddleware::LEVEL_FORCED`.
pub const LEVEL_FORCED: i64 = 10;
/// `HTTPCacheControlMiddleware::LEVEL_DISABLED`.
pub const LEVEL_DISABLED: i64 = 3;
/// `HTTPCacheControlMiddleware::LEVEL_PRIVATE`.
pub const LEVEL_PRIVATE: i64 = 2;
/// `HTTPCacheControlMiddleware::LEVEL_PUBLIC`.
pub const LEVEL_PUBLIC: i64 = 1;
/// `HTTPCacheControlMiddleware::LEVEL_ENABLED`.
pub const LEVEL_ENABLED: i64 = 0;

const NON_DISABLED: [&str; 3] = [STATE_ENABLED, STATE_PRIVATE, STATE_PUBLIC];

/// The value of a directive: `true` (a bare directive), `false` (unset) or a value (`max-age=60`)
#[derive(Clone, Debug, PartialEq)]
pub enum DirectiveValue {
    /// A bare directive (`no-cache`).
    True,
    /// The directive is unset.
    False,
    /// A directive with a value (`max-age=60`).
    Value(String),
}

impl From<bool> for DirectiveValue {
    fn from(b: bool) -> Self {
        if b { DirectiveValue::True } else { DirectiveValue::False }
    }
}

impl From<i64> for DirectiveValue {
    fn from(v: i64) -> Self {
        DirectiveValue::Value(v.to_string())
    }
}

#[derive(Clone, Debug)]
/// `SilverStripe\Control\Middleware\HTTPCacheControlMiddleware`: the cache state of the response.
pub struct HTTPCacheControlMiddleware {
    /// `$stateDirectives`: state => [directive => value], in insertion order
    state_directives: Vec<(String, Vec<(String, DirectiveValue)>)>,
    state: Option<String>,
    forcing_level: Option<i64>,
    vary: Option<Vec<String>>,
    modification_date: Option<i64>,
}

thread_local! {
    static SINGLETON: RefCell<Option<HTTPCacheControlMiddleware>> = const { RefCell::new(None) };
}

fn config(name: &str) -> Option<ConfigValue> {
    crate::core::config::config::Config::for_class(CLASS).get(name, Exclude::NONE)
}

fn d(names: &[&str]) -> Vec<(String, DirectiveValue)> {
    names.iter().map(|n| (n.to_string(), DirectiveValue::True)).collect()
}

/// gmdate('D, d M Y H:i:s', $ts) . ' GMT'
fn http_date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0).map(|t| t.format("%a, %d %b %Y %H:%M:%S GMT").to_string()).unwrap_or_default()
}

impl Default for HTTPCacheControlMiddleware {
    fn default() -> Self {
        HTTPCacheControlMiddleware {
            state_directives: vec![
                (STATE_DISABLED.into(), d(&["no-cache", "no-store", "must-revalidate"])),
                (STATE_PRIVATE.into(), d(&["private", "must-revalidate"])),
                (STATE_PUBLIC.into(), d(&["public", "must-revalidate"])),
                (STATE_ENABLED.into(), d(&["no-cache", "must-revalidate"])),
            ],
            state: None,
            forcing_level: None,
            vary: None,
            modification_date: None,
        }
    }
}

impl HTTPCacheControlMiddleware {
    /// HTTPCacheControlMiddleware::singleton(): `f` with this request's instance
    pub fn with_singleton<R>(f: impl FnOnce(&mut HTTPCacheControlMiddleware) -> R) -> R {
        SINGLETON.with(|s| f(s.borrow_mut().get_or_insert_with(Default::default)))
    }

    /// reset(): Injector::inst()->unregisterNamedObject(__CLASS__)
    pub fn reset() {
        SINGLETON.with(|s| *s.borrow_mut() = None);
    }

    /// getVary(): the explicitly set ones, or the `defaultVary` config keys with a true value
    pub fn get_vary(&self) -> Vec<String> {
        if let Some(v) = &self.vary {
            return v.clone();
        }
        match config("defaultVary") {
            Some(ConfigValue::Array(a)) => a.iter().filter(|(_, v)| !v.is_empty()).map(|(k, _)| k.as_string()).collect(),
            Some(_) => vec![],
            None => vec!["X-Forwarded-Protocol".into()],
        }
    }

    /// addVary($vary): a comma separated string
    pub fn add_vary(&mut self, vary: &str) -> &mut Self {
        let combined = Self::combine_vary(&[self.get_vary(), Self::split_vary(vary)]);
        self.vary = Some(combined);
        self
    }

    /// setVary($vary)
    pub fn set_vary(&mut self, vary: &[String]) -> &mut Self {
        self.vary = Some(Self::combine_vary(&[vary.to_vec()]));
        self
    }

    /// preg_split("/\s*,\s*/", trim($vary)) without the empty parts
    fn split_vary(vary: &str) -> Vec<String> {
        let trimmed = vary.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
        regex::Regex::new(r"\s*,\s*").unwrap().split(trimmed).filter(|p| !p.is_empty() && *p != "0").map(str::to_string).collect()
    }

    /// combineVary(...$varies): array_unique(array_merge(...))
    fn combine_vary(varies: &[Vec<String>]) -> Vec<String> {
        let mut merged: Vec<String> = vec![];
        for v in varies.iter().flatten() {
            if !merged.contains(v) {
                merged.push(v.clone());
            }
        }
        merged
    }

    /// registerModificationDate($date): a timestamp or a strtotime() string
    pub fn register_modification_date(&mut self, date: &str) -> &mut Self {
        let timestamp = match date.trim().parse::<f64>() {
            Ok(n) => Some(n as i64),
            Err(_) => crate::php_ops::strtotime(date, chrono::Local::now().naive_local())
                .and_then(|t| t.and_local_timezone(chrono::Local).single())
                .map(|t| t.timestamp()),
        };
        if let Some(ts) = timestamp {
            if self.modification_date.is_none_or(|m| ts > m) {
                self.modification_date = Some(ts);
            }
        }
        self
    }

    fn has_state(&self, state: &str) -> bool {
        self.state_directives.iter().any(|(s, _)| s == state)
    }

    /// setState($state)
    fn set_state(&mut self, state: &str) -> Result<&mut Self, String> {
        if !self.has_state(state) {
            return Err(format!("Invalid state {state}"));
        }
        self.state = Some(state.to_string());
        Ok(self)
    }

    /// getState()
    pub fn get_state(&self) -> String {
        match &self.state {
            Some(s) if !s.is_empty() => s.clone(),
            _ => config("defaultState").map(|v| v.to_php_string()).unwrap_or_else(|| STATE_ENABLED.into()),
        }
    }

    /// applyChangeLevel($level, $force)
    fn apply_change_level(&mut self, level: i64, force: bool) -> bool {
        let forcing_level = level + if force { LEVEL_FORCED } else { 0 };
        if forcing_level < self.get_forcing_level() {
            return false;
        }
        self.forcing_level = Some(forcing_level);
        true
    }

    /// setStateDirective($states, $directive, $value = true)
    pub fn set_state_directive(&mut self, states: &[&str], directive: &str, value: DirectiveValue) -> Result<&mut Self, String> {
        let allowed: Vec<String> = match config("allowed_directives") {
            Some(ConfigValue::Array(a)) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
            _ => ["public", "private", "no-cache", "max-age", "s-maxage", "must-revalidate", "proxy-revalidate", "no-store", "no-transform"].map(String::from).to_vec(),
        };
        let directive = directive.to_lowercase();
        if !allowed.contains(&directive) {
            return Err(format!("Directive {directive} is not allowed"));
        }
        for state in states {
            let Some((_, directives)) = self.state_directives.iter_mut().find(|(s, _)| s == state) else {
                return Err(format!("Invalid state {state}"));
            };
            if value == DirectiveValue::False {
                directives.retain(|(k, _)| *k != directive);
            } else if let Some(entry) = directives.iter_mut().find(|(k, _)| *k == directive) {
                entry.1 = value.clone();
            } else {
                directives.push((directive.clone(), value.clone()));
            }
        }
        Ok(self)
    }

    /// setStateDirectivesFromArray($states, $directives)
    pub fn set_state_directives_from_array(&mut self, states: &[&str], directives: &[(&str, DirectiveValue)]) -> Result<&mut Self, String> {
        for (directive, value) in directives {
            self.set_state_directive(states, directive, value.clone())?;
        }
        Ok(self)
    }

    /// removeStateDirective($states, $directive)
    pub fn remove_state_directive(&mut self, states: &[&str], directive: &str) -> Result<&mut Self, String> {
        self.set_state_directive(states, directive, DirectiveValue::False)
    }

    /// hasStateDirective($state, $directive)
    pub fn has_state_directive(&self, state: &str, directive: &str) -> bool {
        !matches!(self.get_state_directive(state, directive), DirectiveValue::False)
    }

    /// hasDirective($directive)
    pub fn has_directive(&self, directive: &str) -> bool {
        self.has_state_directive(&self.get_state(), directive)
    }

    /// getStateDirective($state, $directive): false when not set
    pub fn get_state_directive(&self, state: &str, directive: &str) -> DirectiveValue {
        let directive = directive.to_lowercase();
        self.state_directives
            .iter()
            .find(|(s, _)| s == state)
            .and_then(|(_, ds)| ds.iter().find(|(k, _)| *k == directive))
            .map(|(_, v)| v.clone())
            .unwrap_or(DirectiveValue::False)
    }

    /// getDirective($directive)
    pub fn get_directive(&self, directive: &str) -> DirectiveValue {
        self.get_state_directive(&self.get_state(), directive)
    }

    /// getStateDirectives($state)
    pub fn get_state_directives(&self, state: &str) -> &[(String, DirectiveValue)] {
        self.state_directives.iter().find(|(s, _)| s == state).map(|(_, d)| d.as_slice()).unwrap_or(&[])
    }

    /// getDirectives()
    pub fn get_directives(&self) -> &[(String, DirectiveValue)] {
        let state = self.get_state();
        self.get_state_directives(&state)
    }

    /// setNoStore($noStore = true)
    pub fn set_no_store(&mut self, no_store: bool) -> &mut Self {
        if no_store {
            let _ = self.set_state_directive(&NON_DISABLED, "no-store", DirectiveValue::True);
            let _ = self.remove_state_directive(&NON_DISABLED, "max-age");
            let _ = self.remove_state_directive(&NON_DISABLED, "s-maxage");
        } else {
            let _ = self.remove_state_directive(&NON_DISABLED, "no-store");
        }
        self
    }

    /// setNoCache($noCache = true)
    pub fn set_no_cache(&mut self, no_cache: bool) -> &mut Self {
        if no_cache {
            let _ = self.set_state_directive(&NON_DISABLED, "no-cache", DirectiveValue::True);
            let _ = self.remove_state_directive(&NON_DISABLED, "max-age");
            let _ = self.remove_state_directive(&NON_DISABLED, "s-maxage");
        } else {
            let _ = self.remove_state_directive(&NON_DISABLED, "no-cache");
        }
        self
    }

    /// setMaxAge($age)
    pub fn set_max_age(&mut self, age: i64) -> &mut Self {
        let _ = self.set_state_directive(&NON_DISABLED, "max-age", age.into());
        if age != 0 {
            let _ = self.remove_state_directive(&NON_DISABLED, "no-cache");
            let _ = self.remove_state_directive(&NON_DISABLED, "no-store");
        }
        self
    }

    /// setSharedMaxAge($age)
    pub fn set_shared_max_age(&mut self, age: i64) -> &mut Self {
        let _ = self.set_state_directive(&NON_DISABLED, "s-maxage", age.into());
        if age != 0 {
            let _ = self.remove_state_directive(&NON_DISABLED, "no-cache");
            let _ = self.remove_state_directive(&NON_DISABLED, "no-store");
        }
        self
    }

    /// setMustRevalidate($mustRevalidate = true)
    pub fn set_must_revalidate(&mut self, must_revalidate: bool) -> &mut Self {
        let _ = self.set_state_directive(&NON_DISABLED, "must-revalidate", must_revalidate.into());
        self
    }

    /// enableCache($force = false, $maxAge = null)
    pub fn enable_cache(&mut self, force: bool, max_age: Option<i64>) -> &mut Self {
        if self.apply_change_level(LEVEL_ENABLED, force) {
            let _ = self.set_state(STATE_ENABLED);
        }
        if let Some(age) = max_age {
            self.set_max_age(age);
        }
        self
    }

    /// disableCache($force = false)
    pub fn disable_cache(&mut self, force: bool) -> &mut Self {
        if self.apply_change_level(LEVEL_DISABLED, force) {
            let _ = self.set_state(STATE_DISABLED);
        }
        self
    }

    /// privateCache($force = false)
    pub fn private_cache(&mut self, force: bool) -> &mut Self {
        if self.apply_change_level(LEVEL_PRIVATE, force) {
            let _ = self.set_state(STATE_PRIVATE);
        }
        self
    }

    /// publicCache($force = false, $maxAge = null)
    pub fn public_cache(&mut self, force: bool, max_age: Option<i64>) -> &mut Self {
        if self.apply_change_level(LEVEL_PUBLIC, force) {
            let _ = self.set_state(STATE_PUBLIC);
        }
        if let Some(age) = max_age {
            self.set_max_age(age);
        }
        self
    }

    /// applyToResponse($response): the generated headers the response does not have yet
    pub fn apply_to_response(&self, response: &mut HTTPResponse) -> &Self {
        for (name, value) in self.generate_headers_for(response) {
            if response.get_header(name).is_none_or(|v| v.is_empty()) {
                response.add_header(name, &value);
            }
        }
        self
    }

    /// generateCacheHeader()
    fn generate_cache_header(&self) -> String {
        self.get_directives()
            .iter()
            .map(|(k, v)| match v {
                DirectiveValue::True => k.clone(),
                DirectiveValue::False => format!("{k}="),
                DirectiveValue::Value(v) => format!("{k}={v}"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// generateHeadersFor($response): the non-empty ones of Last-Modified, Vary, Cache-Control, Expires
    pub fn generate_headers_for(&self, response: &HTTPResponse) -> Vec<(&'static str, String)> {
        [
            ("Last-Modified", self.generate_last_modified_header()),
            ("Vary", self.generate_vary_header(response)),
            ("Cache-Control", Some(self.generate_cache_header())),
            ("Expires", self.generate_expires_header()),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.filter(|v| !v.is_empty() && v != "0").map(|v| (k, v)))
        .collect()
    }

    /// getForcingLevel() (protected in PHP)
    pub fn forcing_level_of(&self) -> i64 {
        self.get_forcing_level()
    }

    /// getForcingLevel()
    fn get_forcing_level(&self) -> i64 {
        match self.forcing_level {
            Some(l) => l,
            None => config("defaultForcingLevel").map(|v| v.to_php_string().parse().unwrap_or(0)).unwrap_or(0),
        }
    }

    /// generateVaryHeader($response)
    fn generate_vary_header(&self, response: &HTTPResponse) -> Option<String> {
        let mut vary = self.get_vary();
        if let Some(existing) = response.get_header("Vary").filter(|v| !v.is_empty()) {
            vary = Self::combine_vary(&[vary, Self::split_vary(existing)]);
        }
        (!vary.is_empty()).then(|| vary.join(", "))
    }

    /// generateLastModifiedHeader()
    fn generate_last_modified_header(&self) -> Option<String> {
        self.modification_date.filter(|d| *d != 0).map(http_date)
    }

    /// generateExpiresHeader()
    fn generate_expires_header(&self) -> Option<String> {
        let max_age = match self.get_directive("max-age") {
            DirectiveValue::False => return None,
            DirectiveValue::True => 1,
            DirectiveValue::Value(v) => v.parse::<i64>().unwrap_or(0),
        };
        Some(http_date(chrono::Utc::now().timestamp() + max_age))
    }

    /// augmentState($request, $response): errors and redirects are never cached, a session makes the
    /// response private; `has_session_data` is `$request->getSession()->getAll()`
    pub fn augment_state(&mut self, response: &HTTPResponse, has_session_data: bool) {
        if response.is_error() || response.is_redirect() {
            self.disable_cache(true);
        } else if has_session_data {
            self.private_cache(false);
        }
    }

    /// process() before `$delegate`: a flushed kernel (Kernel::isFlushed()) disables the cache
    pub fn process_request(&mut self, kernel_is_flushed: bool) {
        if kernel_is_flushed {
            self.disable_cache(true);
        }
    }

    /// process() after `$delegate`: augmentState() and applyToResponse()
    pub fn process_response(&mut self, request: &HTTPRequest, response: &mut HTTPResponse) {
        let has_session_data = request.get_session().is_ok_and(|s| s.borrow().has_data());
        self.augment_state(response, has_session_data);
        self.apply_to_response(response);
    }
}

impl HTTPMiddleware for HTTPCacheControlMiddleware {
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        let mut response = delegate(request);
        self.process_response(request, &mut response);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_headers() {
        let mut m = HTTPCacheControlMiddleware::default();
        let mut r = HTTPResponse::create("x");
        m.apply_to_response(&mut r);
        assert_eq!(r.get_header("cache-control"), Some("no-cache, must-revalidate"));
        assert_eq!(r.get_header("vary"), Some("X-Forwarded-Protocol"));
        // a forced disable wins over a later private
        m.disable_cache(true).private_cache(false);
        assert_eq!(m.get_state(), STATE_DISABLED);
        let mut m = HTTPCacheControlMiddleware::default();
        m.public_cache(false, Some(60));
        let mut r = HTTPResponse::create("x");
        r.add_header("Vary", "Accept, X-Forwarded-Protocol");
        m.apply_to_response(&mut r);
        assert_eq!(r.get_header("cache-control"), Some("public, must-revalidate, max-age=60"));
        assert_eq!(r.get_header("vary"), Some("Accept, X-Forwarded-Protocol"));
        assert!(r.get_header("expires").is_some());
        assert!(m.set_state_directive(&[STATE_PUBLIC], "bogus", DirectiveValue::True).is_err());
        m.add_vary("Cookie , Accept");
        assert_eq!(m.get_vary(), vec!["X-Forwarded-Protocol", "Cookie", "Accept"]);
        let mut redirect = HTTPResponse::create("");
        redirect.redirect("/x", 302);
        m.augment_state(&redirect, false);
        assert_eq!(m.get_state(), STATE_DISABLED);
    }
}
