//! `SilverStripe\SessionManager\Middleware\LoginSessionMiddleware`: logs out a member whose LoginSession was
//! revoked or belongs to someone else; refreshes LastAccessed after last_accessed_threshold.

use framework::control::request::HttpRequest;
use framework::orm::{db_now, DataStore};
use framework::security::{Auth, AuthenticatedMiddleware};

use crate::models::login_session::{LoginSession, last_accessed_threshold};
use crate::security::log_in_authentication_handler::LogInAuthenticationHandler;

/// `LoginSessionMiddleware`: the authenticated middleware that checks the request's LoginSession.
pub struct LoginSessionMiddleware;

/// The middleware instance.
pub static INSTANCE: LoginSessionMiddleware = LoginSessionMiddleware;

fn timestamp(datetime: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(datetime, "%Y-%m-%d %H:%M:%S").map(|t| t.and_utc().timestamp()).unwrap_or(0)
}

impl AuthenticatedMiddleware for LoginSessionMiddleware {
    fn process(&self, store: &DataStore, req: &HttpRequest, auth: &mut Auth) {
        let id = auth.session.get_int(&LogInAuthenticationHandler::get_session_variable()).unwrap_or(0);
        crate::models::login_session::set_request_login_session_id(id);
        let Some(member) = auth.member.clone() else { return };
        match LoginSession::by_id(store, id) {
            // revoked, or a mismatched member / session: log out (RememberLoginHash::setLogoutAcrossDevices(false))
            None => auth.log_out(store, req),
            Some(s) if s.member_id != member.id => auth.log_out(store, req),
            Some(mut s) => {
                // Update LastAccessed date and IP address if > that threshold
                if timestamp(&db_now()) > timestamp(&s.last_accessed) + last_accessed_threshold() {
                    s.update_last_accessed(store, Some(req));
                }
            }
        }
    }
}
