//! `SilverStripe\Security\SecurityToken` – the CSRF token of the session (`SecurityID`).

use crate::control::session::Session;
use crate::php_serialize::PhpValue;
use crate::security::random_generator::RandomGenerator;

/// `SecurityToken`: the session's CSRF token.
pub struct SecurityToken;

/// SecurityToken::$enabled
static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

impl SecurityToken {
    /// disable(): SecurityToken::inst() is a NullSecurityToken from now on
    pub fn disable() {
        ENABLED.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// enable()
    pub fn enable() {
        ENABLED.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// is_enabled()
    pub fn is_enabled() -> bool {
        ENABLED.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// SecurityToken.default_name
    pub const DEFAULT_NAME: &'static str = "SecurityID";

    /// getValue(): the token of the session, generated (randomToken('sha1')) and stored on first use
    pub fn get_value(session: &mut Session) -> String {
        if let Some(v) = session.get_str(Self::DEFAULT_NAME).filter(|v| !v.is_empty()) {
            return v;
        }
        let v = RandomGenerator::random_token_sha1();
        session.set(Self::DEFAULT_NAME, PhpValue::str(v.clone()));
        v
    }

    /// check($compare): the given value is the token of the session
    pub fn check(session: &Session, compare: Option<&str>) -> bool {
        match (session.get_str(Self::DEFAULT_NAME).filter(|v| !v.is_empty()), compare) {
            (Some(v), Some(c)) => v == c,
            _ => false,
        }
    }
}

/// SecurityToken::inst()->getValue()
pub fn security_token(session: &mut Session) -> String {
    SecurityToken::get_value(session)
}
