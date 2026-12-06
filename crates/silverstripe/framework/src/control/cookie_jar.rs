//! `SilverStripe\Control\CookieJar` – the default Cookie_Backend: the cookies of the request
//! (`existing`), with the ones set since (`current`, `new`). setcookie() headers are collected
//! in `sent` for the response (they are never sent before the application returns).

use super::cookie::Cookie;
use super::cookie_backend::CookieBackend;
use super::director::Director;
use super::urldecode;
use crate::php_ops::setcookie;

#[derive(Clone, Debug, Default)]
/// `SilverStripe\Control\CookieJar`: the request's cookies plus the ones set since.
pub struct CookieJar {
    existing: Vec<(String, String)>,
    current: Vec<(String, String)>,
    new: Vec<(String, String)>,
    sent: Vec<String>,
}

fn find<'a>(cookies: &'a [(String, String)], name: &str) -> Option<&'a String> {
    cookies.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn put(cookies: &mut Vec<(String, String)>, name: &str, value: &str) {
    match cookies.iter_mut().find(|(k, _)| k == name) {
        Some(c) => c.1 = value.to_string(),
        None => cookies.push((name.to_string(), value.to_string())),
    }
}

impl CookieJar {
    /// __construct(array $cookies = []): without an argument, `$_COOKIE`
    pub fn new(cookies: Vec<(String, String)>) -> CookieJar {
        CookieJar { existing: cookies.clone(), current: cookies, ..CookieJar::default() }
    }

    /// `$_COOKIE` of a `Cookie:` header: names with `.` or ` ` become `_`, values are
    /// urldecoded, the first of a name wins
    pub fn cookies_from_header(headers: &[&str]) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for h in headers {
            for part in h.split(';') {
                let part = part.trim_start_matches([' ', '\t']);
                let (k, v) = part.split_once('=').unwrap_or((part, ""));
                if k.is_empty() {
                    continue;
                }
                let k = k.replace(['.', ' '], "_");
                if find(&out, &k).is_none() {
                    out.push((k, urldecode(v)));
                }
            }
        }
        out
    }

    /// outputCookie(): setcookie() – the headers are not sent yet, so it always succeeds
    #[allow(clippy::too_many_arguments)]
    fn output_cookie(&mut self, name: &str, value: Option<&str>, expiry: i64, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<bool, String> {
        let same_site = if same_site.is_empty() { Cookie::get_default_same_site() } else { same_site.to_string() };
        Cookie::validate_same_site(&same_site)?;
        let secure = Self::cookie_is_secure(&same_site, secure);
        match setcookie(name, value, expiry, path.unwrap_or(""), domain.unwrap_or(""), secure, http_only, &same_site) {
            Some(h) => {
                self.sent.push(h);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// cookieIsSecure()
    fn cookie_is_secure(same_site: &str, secure: bool) -> bool {
        if same_site == "None" { true } else { secure }
    }
}

impl CookieBackend for CookieJar {
    fn set(&mut self, name: &str, value: Option<&str>, expiry: f64, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String> {
        let same_site = if same_site.is_empty() { Cookie::get_default_same_site() } else { same_site.to_string() };
        Cookie::validate_same_site(&same_site)?;
        // are we setting or clearing a cookie? false values are reserved for clearing cookies
        let clear = value.is_none_or(str::is_empty) || expiry < 0.0;
        let value = if clear { None } else { value };
        // expiry 0 is a special case where we set a cookie for the current user session
        let expiry = if expiry != 0.0 {
            if clear { -1 } else { (crate::view::dbfield::now().and_utc().timestamp() as f64 + 86400.0 * expiry) as i64 }
        } else {
            0
        };
        let path = match path.filter(|p| !p.is_empty()) {
            Some(p) => p.to_string(),
            None => Director::base_url(),
        };
        self.output_cookie(name, value, expiry, Some(&path), domain, secure, http_only, &same_site)?;
        if clear {
            self.new.retain(|(k, _)| k != name);
            self.current.retain(|(k, _)| k != name);
        } else if let Some(v) = value {
            put(&mut self.new, name, v);
            put(&mut self.current, name, v);
        }
        Ok(())
    }

    fn get(&self, name: &str, include_unsent: bool) -> Option<String> {
        let cookies = if include_unsent { &self.current } else { &self.existing };
        if let Some(v) = find(cookies, name) {
            return Some(v.clone());
        }
        // Normalise cookie names by replacing '.' with '_'
        find(cookies, &name.replace('.', "_")).cloned()
    }

    fn get_all(&self, include_unsent: bool) -> Vec<(String, String)> {
        if include_unsent { self.current.clone() } else { self.existing.clone() }
    }

    fn force_expiry(&mut self, name: &str, path: Option<&str>, domain: Option<&str>, secure: bool, http_only: bool, same_site: &str) -> Result<(), String> {
        self.set(name, None, -1.0, path, domain, secure, http_only, same_site)
    }

    fn take_sent(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_and_expire() {
        let mut jar = CookieJar::new(CookieJar::cookies_from_header(&["a.b=1; c=x%20y; c=2"]));
        assert_eq!(jar.get("a.b", true), Some("1".into()));
        assert_eq!(jar.get("c", false), Some("x y".into()));
        jar.set("d", Some("1"), 0.0, None, None, false, true, "Strict").unwrap();
        assert_eq!(jar.get("d", true), Some("1".into()));
        assert_eq!(jar.get("d", false), None);
        jar.force_expiry("c", None, None, false, true, "").unwrap();
        assert_eq!(jar.get("c", true), None);
        assert!(jar.set("e", Some("1"), 0.0, None, None, false, true, "Bad").is_err());
        assert_eq!(
            jar.take_sent(),
            vec![
                "d=1; path=/; HttpOnly; SameSite=Strict".to_string(),
                "c=deleted; expires=Thu, 01 Jan 1970 00:00:01 GMT; Max-Age=0; path=/; HttpOnly; SameSite=Lax".to_string(),
            ]
        );
    }
}
