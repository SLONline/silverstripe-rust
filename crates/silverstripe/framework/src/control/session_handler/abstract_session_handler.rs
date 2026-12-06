//! SilverStripe\Control\SessionHandler\AbstractSessionHandler – what the save handlers share

use crate::core::config::config::Config;

/// `session.gc_maxlifetime` (php.ini default)
pub const GC_MAXLIFETIME: i64 = 1440;

/// `SilverStripe\Control\SessionHandler\AbstractSessionHandler` (shared helpers).
pub struct AbstractSessionHandler;

impl AbstractSessionHandler {
    /// getLifetime(): the session timeout, else session.gc_maxlifetime
    pub fn get_lifetime() -> i64 {
        let cookie_lifetime = Config::for_class(crate::control::session::CLASS).get_int("timeout").unwrap_or(0);
        if cookie_lifetime != 0 {
            return cookie_lifetime;
        }
        GC_MAXLIFETIME
    }

    /// checkSessionID($id): `RuntimeException('Invalid session ID')` unless /^[a-zA-Z0-9,-]{22,256}$/
    pub fn check_session_id(id: &str) -> Result<(), String> {
        if (22..=256).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b',' || b == b'-') {
            return Ok(());
        }
        Err("Invalid session ID".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_ids() {
        assert!(AbstractSessionHandler::check_session_id("abcdefghijklmnopqrstuv").is_ok());
        assert!(AbstractSessionHandler::check_session_id("abc").is_err());
        assert!(AbstractSessionHandler::check_session_id("abcdefghijklmnopqrstu$").is_err());
        assert!(AbstractSessionHandler::check_session_id(&"a".repeat(257)).is_err());
    }
}
