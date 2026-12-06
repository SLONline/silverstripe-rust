//! `SilverStripe\Security\SudoMode\SudoModeServiceInterface` – checks and activates sudo mode in a session.

use crate::control::session::Session;

/// `SudoModeServiceInterface`: checks and activates sudo mode for a session.
pub trait SudoModeServiceInterface {
    /// check(): whether sudo mode is active for the session
    fn check(&self, session: &Session) -> bool;
    /// activate(): register the activation of sudo mode for the session
    fn activate(&self, session: &mut Session) -> bool;
    /// getLifetime(): how long sudo mode stays active, in minutes
    fn get_lifetime(&self) -> i64;
}
