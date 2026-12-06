//! `SilverStripe\SessionManager\Extensions\RememberLoginHashExtension`: has_one LoginSession; hands a new hash
//! to LogInAuthenticationHandler and restores the LoginSession ID when the cookies renew the session.

use framework::control::session::Session;
use framework::php_serialize::PhpValue;
use framework::security::remember::{RememberLoginHash, RememberLoginHashExtension as Extension};

use crate::security::log_in_authentication_handler::LogInAuthenticationHandler;

/// has_one
pub const HAS_ONE: &[(&str, &str)] = &[("LoginSession", crate::models::login_session::CLASS)];

/// `RememberLoginHashExtension` (Extension of RememberLoginHash).
pub struct RememberLoginHashExtension;

/// The extension instance registered with RememberLoginHash.
pub static INSTANCE: RememberLoginHashExtension = RememberLoginHashExtension;

impl Extension for RememberLoginHashExtension {
    /// onAfterGenerateToken()
    fn on_after_generate_token(&self, hash: &RememberLoginHash) {
        LogInAuthenticationHandler::set_remember_login_hash(hash);
    }

    /// onAfterRenewSession()
    fn on_after_renew_session(&self, hash: &RememberLoginHash, session: &mut Session) {
        session.set(&LogInAuthenticationHandler::get_session_variable(), PhpValue::Int(hash.login_session_id));
    }
}
