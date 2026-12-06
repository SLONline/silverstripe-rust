//! `SilverStripe\Security\BasicAuth` – HTTP Basic authentication of a request with the CMS login
//! (SS_USE_BASIC_AUTH / BasicAuth.entire_site_protected).

use crate::control::request::HttpRequest;
use crate::control::Response;
use crate::core::environment::Environment;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::member_authenticator::member_authenticator::MemberAuthenticator;
use crate::security::Member;

/// BasicAuth::USE_BASIC_AUTH
pub const USE_BASIC_AUTH: &str = "SS_USE_BASIC_AUTH";
/// BasicAuth::AUTH_PERMISSION
pub const AUTH_PERMISSION: &str = "ADMIN";
/// BasicAuth.entire_site_protected
pub fn entire_site_protected() -> bool {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\BasicAuth").get_bool("entire_site_protected")
}
/// BasicAuth.entire_site_protected_code
pub fn entire_site_protected_code() -> String {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\BasicAuth").get_string("entire_site_protected_code").unwrap_or_default()
}
/// BasicAuth.entire_site_protected_message
pub fn entire_site_protected_message() -> String {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\BasicAuth").get_string("entire_site_protected_message").unwrap_or_default()
}

/// `BasicAuth`: HTTP Basic authentication against members.
pub struct BasicAuth;

impl BasicAuth {
    /// protect_entire_site($protect, $code, $message)
    pub fn protect_entire_site(protect: bool, code: &str, message: Option<&str>) {
        use ::config::value::ConfigValue;
        let config = crate::core::config::config::Config::for_class("SilverStripe\\Security\\BasicAuth");
        config.set("entire_site_protected", ConfigValue::Bool(protect));
        config.set("entire_site_protected_code", ConfigValue::Str(code.to_string()));
        if let Some(message) = message.filter(|m| !m.is_empty()) {
            config.set("entire_site_protected_message", ConfigValue::Str(message.to_string()));
        }
    }
}

impl BasicAuth {
    /// `$request->getHeader('PHP_AUTH_USER')` / `PHP_AUTH_PW`: the credentials of the Authorization header
    pub fn credentials(req: &HttpRequest) -> Option<(String, String)> {
        let value = req.header("authorization")?.trim();
        let (scheme, encoded) = value.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("basic") {
            return None;
        }
        let decoded = String::from_utf8(base64_decode(encoded.trim())?).ok()?;
        let (user, pw) = decoded.split_once(':')?;
        Some((user.to_string(), pw.to_string()))
    }

    /// requireLogin($request, $realm, $permissionCode, $tryUsingSessionLogin): the member, or the
    /// 401 response of the HTTPResponse_Exception
    pub fn require_login(
        store: &DataStore,
        req: &HttpRequest,
        current_user: Option<&Member>,
        realm: &str,
        permission_code: Option<&str>,
        try_using_session_login: bool,
    ) -> Result<Member, Response> {
        let creds = Self::credentials(req);
        let mut member = None;
        if let Some((user, pw)) = creds.as_ref().filter(|(u, p)| !u.is_empty() && !p.is_empty()) {
            // the applicable authenticators (Authenticator::LOGIN): MemberAuthenticator
            member = MemberAuthenticator::authenticate(store, user, pw, req).ok();
        }
        if member.is_none() && try_using_session_login {
            member = current_user.cloned();
        }
        let has_user = creds.as_ref().is_some_and(|(u, _)| !u.is_empty());
        let unauthorised = |body: Option<&str>| Response {
            status: 401,
            headers: vec![("www-authenticate", format!("Basic realm=\"{realm}\""))],
            body: body.unwrap_or_default().to_string(),
        };
        // If we've failed the authentication mechanism, then show the login form
        let Some(member) = member else {
            return Err(unauthorised(Some(if has_user { "That username / password isn't recognised" } else { "Please enter a username and password." })));
        };
        if let Some(code) = permission_code.filter(|c| !c.is_empty()) {
            if !member.check(&[code]) {
                return Err(unauthorised(has_user.then_some("That user is not an administrator.")));
            }
        }
        Ok(member)
    }

    /// The permission code protect_site_if_necessary() requires: entire_site_protected_code, or
    /// SS_USE_BASIC_AUTH (legacy 1 / true = ADMIN); None = not enabled
    pub fn site_permission_code() -> Option<String> {
        if entire_site_protected() {
            return Some(entire_site_protected_code().into());
        }
        match Environment::get_env(USE_BASIC_AUTH) {
            Some(v) if v.truthy() => Some(match v {
                PhpValue::Str(s) if !is_numeric(&s) => s,
                _ => AUTH_PERMISSION.into(),
            }),
            _ => None,
        }
    }

    /// protect_site_if_necessary($request)
    pub fn protect_site_if_necessary(store: &DataStore, req: &HttpRequest) -> Result<(), Response> {
        let Some(code) = Self::site_permission_code() else { return Ok(()) };
        Self::require_login(store, req, None, &entire_site_protected_message(), Some(&code), false).map(|_| ())
    }
}

/// is_numeric() of a string
fn is_numeric(s: &str) -> bool {
    let t = s.trim_start();
    !t.is_empty() && t.parse::<f64>().is_ok() && !t.ends_with(char::is_whitespace)
}

/// base64_decode(): None for a character outside the alphabet
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_credentials() {
        assert_eq!(base64_decode("YWRtaW46cGFzcw==").unwrap(), b"admin:pass");
        assert!(is_numeric("1") && !is_numeric("ADMIN"));
    }
}
