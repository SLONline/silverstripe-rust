//! `SilverStripe\Control\Cookie` – static access to the Cookie_Backend service (a CookieJar per
//! request, registered on this thread).

use std::cell::RefCell;

use super::cookie_backend::CookieBackend;
use super::cookie_jar::CookieJar;
use super::director::Director;
use crate::core::config::config_for_class::ConfigForClass;

/// PHP class name of `Cookie`.
pub const CLASS: &str = "SilverStripe\\Control\\Cookie";

thread_local! {
    /// Injector service Cookie_Backend (CookieJar)
    static INST: RefCell<Box<dyn CookieBackend>> = RefCell::new(Box::new(CookieJar::default()));
}

/// `SilverStripe\Control\Cookie` (static API).
pub struct Cookie;

impl Cookie {
    /// `Cookie::SAMESITE_STRICT`.
    pub const SAMESITE_STRICT: &'static str = "Strict";
    /// `Cookie::SAMESITE_LAX`.
    pub const SAMESITE_LAX: &'static str = "Lax";
    /// `Cookie::SAMESITE_NONE`.
    pub const SAMESITE_NONE: &'static str = "None";

    /// The Cookie_Backend of this request (Injector::inst()->registerService())
    pub fn set_inst(backend: Box<dyn CookieBackend>) {
        INST.with(|i| *i.borrow_mut() = backend);
    }

    /// get_inst()
    pub fn with_inst<R>(f: impl FnOnce(&mut dyn CookieBackend) -> R) -> R {
        INST.with(|i| f(i.borrow_mut().as_mut()))
    }

    /// set($name, $value, $expiry = 90, $path = null, $domain = null, $secure = false, $httpOnly = true, $sameSite = '')
    #[allow(clippy::too_many_arguments)]
    pub fn set(name: &str, value: Option<&str>, expiry: f64, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String> {
        let same_site = if same_site.is_empty() {
            ConfigForClass::new(CLASS).get_string("default_samesite").unwrap_or_else(|| Self::SAMESITE_LAX.into())
        } else {
            same_site.to_string()
        };
        Self::validate_same_site(&same_site)?;
        Self::with_inst(|b| b.set(name, value, expiry, path, domain, secure, http_only, &same_site))
    }

    /// get($name, $includeUnsent = true)
    pub fn get(name: &str, include_unsent: bool) -> Option<String> {
        Self::with_inst(|b| b.get(name, include_unsent))
    }

    /// get_all($includeUnsent = true)
    pub fn get_all(include_unsent: bool) -> Vec<(String, String)> {
        Self::with_inst(|b| b.get_all(include_unsent))
    }

    /// force_expiry($name, $path = null, $domain = null, $secure = false, $httpOnly = true, $sameSite = '')
    pub fn force_expiry(name: &str, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String> {
        Self::with_inst(|b| b.force_expiry(name, path, domain, secure, http_only, same_site))
    }

    /// getDefaultSameSite()
    pub fn get_default_same_site() -> String {
        ConfigForClass::new(CLASS).get_string("default_samesite").unwrap_or_else(|| Self::SAMESITE_LAX.into())
    }

    /// validateSameSite(): LogicException for an unknown value; None without https is logged
    pub fn validate_same_site(same_site: &str) -> Result<(), String> {
        if ![Self::SAMESITE_STRICT, Self::SAMESITE_LAX, Self::SAMESITE_NONE].contains(&same_site) {
            return Err("Cookie samesite must be \"Strict\", \"Lax\", or \"None\"".into());
        }
        if same_site == Self::SAMESITE_NONE && !Director::is_https(Self::get_request().as_ref()) {
            eprintln!("[Warning] Cookie samesite cannot be \"None\" for non-https requests.");
        }
        Ok(())
    }

    /// getRequest(): the current controller's request (Director's registered one)
    fn get_request() -> Option<super::http_request::HTTPRequest> {
        Director::registered_request()
    }
}
