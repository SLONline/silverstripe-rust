//! `SilverStripe\Security\MemberAuthenticator\CookieAuthenticationHandler` – "Keep me signed in": the
//! `alc_enc` (member ID and token) and `alc_device` cookies of a RememberLoginHash.

use sea_query::{Alias, Expr, ExprTrait, Query};

use crate::control::cookie::Cookie;
use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::orm::{db_now, get_i64, get_str, DataStore};
use crate::security::member_authenticator::session_authentication_handler::SessionAuthenticationHandler;
use crate::security::remember_login_hash::{self, RememberLoginHash};
use crate::security::Member;

/// `CookieAuthenticationHandler`: "remember me" login with the device / token cookies.
pub struct CookieAuthenticationHandler;

/// The configured property of the CookieAuthenticationHandler service
fn property(name: &str) -> String {
    crate::core::injector::injector::Injector::inst()
        .get_service_property("SilverStripe\\Security\\MemberAuthenticator\\CookieAuthenticationHandler", name)
        .map(|v| v.to_php_string())
        .unwrap_or_default()
}

/// getTokenCookieName() (`alc_enc`)
pub fn token_cookie() -> String {
    property("TokenCookieName")
}

/// getDeviceCookieName() (`alc_device`)
pub fn device_cookie() -> String {
    property("DeviceCookieName")
}

/// getTokenCookieSameSite() (`$tokenCookieSameSite` Strict)
pub fn token_cookie_same_site() -> String {
    crate::core::injector::injector::Injector::inst()
        .get_service_property("SilverStripe\\Security\\MemberAuthenticator\\CookieAuthenticationHandler", "TokenCookieSameSite")
        .map(|v| v.to_php_string())
        .unwrap_or_else(|| Cookie::SAMESITE_STRICT.into())
}

/// getTokenCookieSecure(): always for SameSite None (`$tokenCookieSecure` true)
pub fn token_cookie_secure() -> bool {
    if token_cookie_same_site() == Cookie::SAMESITE_NONE {
        return true;
    }
    crate::core::injector::injector::Injector::inst()
        .get_service_property("SilverStripe\\Security\\MemberAuthenticator\\CookieAuthenticationHandler", "TokenCookieSecure")
        .map(|v| !v.is_empty())
        .unwrap_or(true)
}

impl CookieAuthenticationHandler {
    /// authenticateRequest(): the member and the hash when the cookies are valid (the hash of the token
    /// matches and has not expired); the caller logs the member in with the session handler
    /// (cascadeInTo) and calls onAfterRenewSession
    pub fn authenticate_request(store: &DataStore, req: &HttpRequest) -> Option<(Member, RememberLoginHash)> {
        let uid_and_token = req.cookie(&token_cookie()).unwrap_or_default();
        let device = req.cookie(&device_cookie())?;
        let (uid, token) = uid_and_token.split_once(':')?;
        if uid.is_empty() || uid == "0" || token.is_empty() || token == "0" {
            return None;
        }
        let member = Member::by_id(store, uid.parse().ok()?)?;
        let hash = member.encrypt_with_user_settings(token)?;
        let rows = store.rows(
            &Query::select()
                .columns(["ID", "DeviceID", "ExpiryDate", "LoginSessionID"].map(Alias::new))
                .from(Alias::new("RememberLoginHash"))
                .and_where(Expr::col(Alias::new("MemberID")).eq(member.id))
                .and_where(Expr::col(Alias::new("DeviceID")).eq(device))
                .and_where(Expr::col(Alias::new("Hash")).eq(hash))
                .limit(1)
                .to_owned(),
        );
        let r = rows.first()?;
        let expiry = get_str(r, "ExpiryDate").unwrap_or_default();
        if db_now() > expiry {
            return None;
        }
        let rh = RememberLoginHash {
            id: get_i64(r, "ID"),
            device_id: get_str(r, "DeviceID").unwrap_or_default(),
            login_session_id: get_i64(r, "LoginSessionID"),
            token: String::new(),
        };
        Some((member, rh))
    }

    /// authenticateRequest() with the session handler of cascadeInTo: the member logged in from the
    /// cookies
    pub fn authenticate_into_session(store: &DataStore, req: &HttpRequest, session: &mut Session) -> Option<Member> {
        let (m, hash) = Self::authenticate_request(store, req)?;
        SessionAuthenticationHandler::log_in(session, &m);
        remember_login_hash::extend_on_after_renew_session(&hash, session);
        Some(m)
    }

    /// logIn(): the hash of this device is replaced; a persistent log in sets the cookies, another
    /// clears them
    pub fn log_in(store: &DataStore, member: &Member, persistent: bool, req: &HttpRequest, session: &mut Session) {
        if let Some(device) = req.cookie(&device_cookie()).filter(|d| !d.is_empty() && d != "0") {
            RememberLoginHash::remove_device(store, &device);
        }
        if !persistent {
            Self::clear_cookies(session);
            return;
        }
        if let Some(h) = RememberLoginHash::generate(store, member) {
            let (secure, same_site) = (token_cookie_secure(), token_cookie_same_site());
            let token = format!("{}:{}", member.id, h.token);
            let _ = Cookie::set(&token_cookie(), Some(&token), remember_login_hash::token_expiry_days() as f64, None, None, secure, true, &same_site);
            let _ = Cookie::set(&device_cookie(), Some(&h.device_id), remember_login_hash::device_expiry_days() as f64, None, None, secure, true, &same_site);
        }
    }

    /// logOut(): the hash of this device is removed, the cookies are cleared
    pub fn log_out(store: &DataStore, member: Option<&Member>, req: &HttpRequest, session: &mut Session) {
        if let Some(m) = member {
            RememberLoginHash::clear(store, m.id, req.cookie(&device_cookie()).as_deref());
        }
        Self::clear_cookies(session);
    }

    /// clearCookies(): Cookie::set(false) + force_expiry of both cookies
    pub fn clear_cookies(_session: &mut Session) {
        let (secure, same_site) = (token_cookie_secure(), token_cookie_same_site());
        let _ = Cookie::set(&token_cookie(), None, 0.0, None, None, secure, true, &same_site);
        let _ = Cookie::set(&device_cookie(), None, 0.0, None, None, secure, true, &same_site);
        let _ = Cookie::force_expiry(&token_cookie(), None, None, secure, true, &same_site);
        let _ = Cookie::force_expiry(&device_cookie(), None, None, secure, true, &same_site);
    }
}
