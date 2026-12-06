//! SilverStripe\SessionManager\Services\GarbageCollectionService – deletes expired login sessions
//! and "remember me" hashes

use crate::orm::data_list::DataList;
use crate::orm::data_object::OrmError;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
/// LoginSession (the model lives in the session-manager crate)
const LOGIN_SESSION: &str = "SilverStripe\\SessionManager\\Models\\LoginSession";
use crate::security::remember_login_hash::CLASS as REMEMBER_LOGIN_HASH;

/// LoginSession.default_session_lifetime
pub fn default_session_lifetime() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Models\\LoginSession").get_int("default_session_lifetime").unwrap_or(0)
}
/// LoginSession.last_accessed_threshold
pub fn last_accessed_threshold() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Models\\LoginSession").get_int("last_accessed_threshold").unwrap_or(0)
}
/// GarbageCollectionService.batch_remove_limit (null: no limit)
pub fn batch_remove_limit() -> Option<usize> {
    crate::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Services\\GarbageCollectionService").get_int("batch_remove_limit").map(|v| v as usize)
}

/// `SilverStripe\SessionManager\Services\GarbageCollectionService`: removes expired login sessions and login hashes.
pub struct GarbageCollectionService;

impl GarbageCollectionService {
    /// LoginSession::getSessionLifetime(): Session.timeout (0) or default_session_lifetime
    pub fn session_lifetime() -> i64 {
        default_session_lifetime()
    }

    /// LoginSession::getMaxAge(): date('Y-m-d H:i:s', now - lifetime - last_accessed_threshold)
    pub fn max_age() -> String {
        let now = crate::view::dbfield::now();
        (now - chrono::Duration::seconds(Self::session_lifetime() + last_accessed_threshold())).format("%Y-%m-%d %H:%M:%S").to_string()
    }

    fn now() -> String {
        crate::view::dbfield::now().format("%Y-%m-%d %H:%M:%S").to_string()
    }

    /// collect()
    pub fn collect(ds: &DataStore) -> Result<(), OrmError> {
        Self::collect_expired_sessions(ds)?;
        Self::collect_implicitly_expired_sessions(ds)?;
        Self::collect_expired_login_hashes(ds)
    }

    /// batchRemoveAll(): delete() of each record of the (limited) list, in a transaction
    fn batch_remove_all(ds: &DataStore, class: &str, where_sql: &str, params: &[PhpValue]) -> Result<(), OrmError> {
        // the list's query: LoginSession LEFT JOIN RememberLoginHash for LoginHash.* filters
        let table = if class == LOGIN_SESSION { "LoginSession" } else { "RememberLoginHash" };
        let join = if class == LOGIN_SESSION && where_sql.contains("\"RememberLoginHash\"") {
            " LEFT JOIN \"RememberLoginHash\" ON \"RememberLoginHash\".\"LoginSessionID\" = \"LoginSession\".\"ID\""
        } else {
            ""
        };
        let limit = batch_remove_limit().map(|l| format!(" LIMIT {l}")).unwrap_or_default();
        let rows = ds
            .prepared(&format!("SELECT DISTINCT \"{table}\".\"ID\" FROM \"{table}\"{join} WHERE {where_sql}{limit}"), params)
            .map_err(OrmError::logic)?;
        let ids: Vec<i64> = rows.iter().filter_map(|r| r.first().and_then(|(_, v)| v.as_number()).map(|n| n as i64)).collect();
        if ids.is_empty() {
            return Ok(());
        }
        ds.query("START TRANSACTION").map_err(OrmError::logic)?;
        for mut record in DataList::create(class).by_ids(&ids).to_vec(ds)? {
            record.delete(ds)?;
        }
        ds.query("COMMIT").map_err(OrmError::logic)?;
        Ok(())
    }

    /// collectExpiredSessions(): non-persistent sessions not accessed since getMaxAge()
    fn collect_expired_sessions(ds: &DataStore) -> Result<(), OrmError> {
        Self::batch_remove_all(
            ds,
            LOGIN_SESSION,
            "(\"LoginSession\".\"LastAccessed\" < ?) AND (\"LoginSession\".\"Persistent\" = ?)",
            &[PhpValue::Str(Self::max_age()), PhpValue::Int(0)],
        )
    }

    /// collectImplicitlyExpiredSessions(): persistent sessions whose login hash expired, and
    /// persistent sessions without a hash that were not accessed since getMaxAge()
    fn collect_implicitly_expired_sessions(ds: &DataStore) -> Result<(), OrmError> {
        Self::batch_remove_all(
            ds,
            LOGIN_SESSION,
            "(\"LoginSession\".\"Persistent\" = ?) AND (\"RememberLoginHash\".\"ExpiryDate\" < ?)",
            &[PhpValue::Int(1), PhpValue::Str(Self::now())],
        )?;
        Self::batch_remove_all(
            ds,
            LOGIN_SESSION,
            "(\"LoginSession\".\"LastAccessed\" < ?) AND (\"LoginSession\".\"Persistent\" = ?) AND (\"RememberLoginHash\".\"ExpiryDate\" IS NULL)",
            &[PhpValue::Str(Self::max_age()), PhpValue::Int(1)],
        )
    }

    /// collectExpiredLoginHashes()
    fn collect_expired_login_hashes(ds: &DataStore) -> Result<(), OrmError> {
        Self::batch_remove_all(
            ds,
            REMEMBER_LOGIN_HASH,
            "(\"RememberLoginHash\".\"ExpiryDate\" < ?)",
            &[PhpValue::Str(Self::now())],
        )
    }
}
