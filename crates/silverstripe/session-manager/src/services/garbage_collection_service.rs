//! `SilverStripe\SessionManager\Services\GarbageCollectionService`: removes expired login sessions and
//! expired RememberLoginHash records.

use framework::orm::{db_now, DataStore};
use framework::php_serialize::PhpValue;

use crate::models::login_session::LoginSession;

/// GarbageCollectionService.batch_remove_limit (null: no limit)
pub fn batch_remove_limit() -> Option<i64> {
    framework::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Services\\GarbageCollectionService").get_int("batch_remove_limit")
}

/// `GarbageCollectionService`.
pub struct GarbageCollectionService;

impl GarbageCollectionService {
    /// collect()
    pub fn collect(&self, store: &DataStore) {
        self.collect_expired_sessions(store);
        self.collect_implicitly_expired_sessions(store);
        self.collect_expired_login_hashes(store);
    }

    /// batchRemoveAll(): `$datalist->limit($limit)`, each record deleted in one transaction
    fn batch_remove_all(&self, store: &DataStore, table: &str, select_sql: &str, params: &[PhpValue]) {
        let limit = batch_remove_limit().map(|l| format!(" LIMIT {l}")).unwrap_or_default();
        let ids: Vec<i64> = store
            .prepared(&format!("{select_sql}{limit}"), params)
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
            .collect();
        if ids.is_empty() {
            return;
        }
        let _ = store.prepared_exec("START TRANSACTION", &[]);
        for id in ids {
            let _ = store.prepared_exec(&format!("DELETE FROM \"{table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(id)]);
        }
        let _ = store.prepared_exec("COMMIT", &[]);
    }

    /// collectExpiredSessions(): non-persistent sessions not accessed within the max age
    fn collect_expired_sessions(&self, store: &DataStore) {
        let max_age = LoginSession::get_max_age();
        self.batch_remove_all(
            store,
            "LoginSession",
            "SELECT \"LoginSession\".\"ID\" FROM \"LoginSession\" WHERE \"LoginSession\".\"LastAccessed\" < ? AND \"LoginSession\".\"Persistent\" = ? ORDER BY \"LoginSession\".\"LastAccessed\" DESC",
            &[PhpValue::Str(max_age), PhpValue::Int(0)],
        );
    }

    /// collectImplicitlyExpiredSessions(): persistent sessions whose login hash expired, or that have no
    /// login hash and were not accessed within the max age
    fn collect_implicitly_expired_sessions(&self, store: &DataStore) {
        let join = "SELECT \"LoginSession\".\"ID\" FROM \"LoginSession\" LEFT JOIN \"RememberLoginHash\" ON \"RememberLoginHash\".\"LoginSessionID\" = \"LoginSession\".\"ID\"";
        self.batch_remove_all(
            store,
            "LoginSession",
            &format!("{join} WHERE \"LoginSession\".\"Persistent\" = ? AND \"RememberLoginHash\".\"ExpiryDate\" < ? ORDER BY \"LoginSession\".\"LastAccessed\" DESC"),
            &[PhpValue::Int(1), PhpValue::Str(db_now())],
        );
        let max_age = LoginSession::get_max_age();
        self.batch_remove_all(
            store,
            "LoginSession",
            &format!("{join} WHERE \"LoginSession\".\"LastAccessed\" < ? AND \"LoginSession\".\"Persistent\" = ? AND \"RememberLoginHash\".\"ExpiryDate\" IS NULL ORDER BY \"LoginSession\".\"LastAccessed\" DESC"),
            &[PhpValue::Str(max_age), PhpValue::Int(1)],
        );
    }

    /// collectExpiredLoginHashes()
    fn collect_expired_login_hashes(&self, store: &DataStore) {
        self.batch_remove_all(
            store,
            "RememberLoginHash",
            "SELECT \"RememberLoginHash\".\"ID\" FROM \"RememberLoginHash\" WHERE \"RememberLoginHash\".\"ExpiryDate\" < ?",
            &[PhpValue::Str(db_now())],
        );
    }
}
