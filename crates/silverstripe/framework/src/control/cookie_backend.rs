//! `SilverStripe\Control\Cookie_Backend` – the interface of a cookie store (CookieJar).

/// `SilverStripe\Control\Cookie_Backend`: a cookie store.
pub trait CookieBackend {
    /// set($name, $value, $expiry = 90, $path = null, $domain = null, $secure = false, $httpOnly = true, $sameSite = '')
    /// `value` None is PHP's false (clear the cookie); `expiry` is in days, 0 for the browser session
    #[allow(clippy::too_many_arguments)]
    fn set(&mut self, name: &str, value: Option<&str>, expiry: f64, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String>;

    /// get($name, $includeUnsent = true)
    fn get(&self, name: &str, include_unsent: bool) -> Option<String>;

    /// getAll($includeUnsent = true)
    fn get_all(&self, include_unsent: bool) -> Vec<(String, String)>;

    /// forceExpiry($name, $path = null, $domain = null, $secure = false, $httpOnly = true, $sameSite = '')
    fn force_expiry(&mut self, name: &str, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String>;

    /// The `Set-Cookie` headers sent so far (PHP's header list), taken off
    fn take_sent(&mut self) -> Vec<String>;
}
