//! `SilverStripe\Security\SudoMode\SudoModeService` – sudo mode is active for `lifetime_minutes` after the
//! member re-entered their password (the activation time is kept in the session).

use super::sudo_mode_service_interface::SudoModeServiceInterface;
use crate::control::session::Session;
use crate::php_serialize::PhpValue;

/// SudoModeService.lifetime_minutes
pub fn lifetime_minutes() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\SudoMode\\SudoModeService").get_int("lifetime_minutes").unwrap_or(0)
}
/// SudoModeService::SUDO_MODE_SESSION_KEY
pub const SUDO_MODE_SESSION_KEY: &str = "sudo-mode-last-activated";

#[derive(Clone, Copy, Debug, Default)]
/// `SudoModeService`: the session-based sudo mode service.
pub struct SudoModeService;

impl SudoModeService {
    /// check(): activated within the last "lifetime" window (`$lastActivated > $now - lifetime * 60`)
    pub fn check_timestamp(last_activated: Option<i64>, now: i64) -> bool {
        match last_activated {
            Some(t) if t != 0 => t > now - lifetime_minutes() * 60,
            // Not activated at all
            _ => false,
        }
    }

    /// check() at the given time (DBDatetime::now())
    pub fn check_at(session: &Session, now: i64) -> bool {
        Self::check_timestamp(session.get_int(SUDO_MODE_SESSION_KEY), now)
    }

    /// activate() at the given time
    pub fn activate_at(session: &mut Session, now: i64) -> bool {
        session.set(SUDO_MODE_SESSION_KEY, PhpValue::Int(now));
        true
    }

    /// deactivate()
    pub fn deactivate(session: &mut Session) {
        session.set(SUDO_MODE_SESSION_KEY, PhpValue::Null);
    }
}

impl SudoModeServiceInterface for SudoModeService {
    fn check(&self, session: &Session) -> bool {
        Self::check_at(session, chrono::Local::now().timestamp())
    }

    fn activate(&self, session: &mut Session) -> bool {
        Self::activate_at(session, chrono::Local::now().timestamp())
    }

    fn get_lifetime(&self) -> i64 {
        lifetime_minutes()
    }
}
