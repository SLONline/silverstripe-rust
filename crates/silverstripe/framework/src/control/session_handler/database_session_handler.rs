//! SilverStripe\Control\SessionHandler\DatabaseSessionHandler – sessions in the `_sessions` table

use std::sync::OnceLock;

use mysql::PooledConn;

use super::abstract_session_handler::AbstractSessionHandler;
use super::{log_error, now_timestamp, SessionHandlerInterface};
use crate::core::config::config::Config;
use crate::orm::connect::db_schema_manager::{require_table, schema_update, DBSchemaManager, IndexReq, IndexSpec};
use crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// PHP class name of `DatabaseSessionHandler`.
pub const CLASS: &str = "SilverStripe\\Control\\SessionHandler\\DatabaseSessionHandler";

type Connector = Box<dyn Fn() -> Option<PooledConn> + Send + Sync>;

/// DB::get_conn() of the server: how a handler gets its connection
static CONNECTOR: OnceLock<Connector> = OnceLock::new();

/// `SilverStripe\Control\SessionHandler\DatabaseSessionHandler`: sessions stored in a database table (`table_name`, default `_sessions`).
pub struct DatabaseSessionHandler {
    /// DB::get_conn() (None: DB::is_active() is false)
    db: Option<DataStore>,
}

impl Default for DatabaseSessionHandler {
    fn default() -> Self {
        let db = CONNECTOR.get().and_then(|c| c()).map(|conn| DataStore::new(conn, std::path::PathBuf::new()));
        DatabaseSessionHandler { db }
    }
}

/// Convert::symbol2sql($name)
fn symbol2sql(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl DatabaseSessionHandler {
    /// the database connection of the server (registered once at startup)
    pub fn set_connector(connector: Connector) {
        let _ = CONNECTOR.set(connector);
    }

    /// a handler with the given database (tests and dev/build)
    pub fn with_store(db: Option<DataStore>) -> DatabaseSessionHandler {
        DatabaseSessionHandler { db }
    }

    /// `private static string $table_name = '_sessions'`
    fn table_name() -> String {
        Config::for_class(CLASS).get_string("table_name").filter(|t| !t.is_empty()).unwrap_or_else(|| "_sessions".into())
    }

    /// requireTable()
    pub fn require_table(&mut self) {
        if let Some(db) = &self.db {
            Self::require_table_in(db);
        }
    }

    /// requireTable() on the given connection (DB::get_conn() of dev/build)
    pub fn require_table_in(db: &DataStore) {
        let fields = vec![
            // ID will automatically be the primary key because of its name
            ("ID".to_string(), "Varchar(64)".to_string()),
            ("Expiry".to_string(), "Int".to_string()),
            ("Data".to_string(), "Text".to_string()),
        ];
        let indexes = vec![("Expiry".to_string(), IndexReq::Spec(IndexSpec { ty: "index".into(), columns: vec!["Expiry".into()] }))];
        let table = Self::table_name();
        let mut sm = MySQLSchemaManager::new(db);
        // DataObject::config()->get('create_table_options') (the MySQLSchemaManager entry)
        schema_update(&mut sm, &mut |sm| require_table(sm, &table, &fields, &indexes, true, Some("ENGINE=InnoDB".into())));
    }

    /// getSqlSelect($id, $allowExpired): (sql, parameters)
    fn get_sql_select(id: &str, allow_expired: bool) -> (String, Vec<PhpValue>) {
        let mut sql = format!("SELECT {} FROM {} WHERE ({} = ?)", symbol2sql("Data"), symbol2sql(&Self::table_name()), symbol2sql("ID"));
        let mut params = vec![PhpValue::str(id)];
        if !allow_expired {
            sql.push_str(&format!(" AND ({} >= ?)", symbol2sql("Expiry")));
            params.push(PhpValue::Int(now_timestamp()));
        }
        (sql, params)
    }

    /// sessionExists($id, $allowExpired)
    fn session_exists(&self, id: &str, allow_expired: bool) -> bool {
        let Some(db) = &self.db else { return false };
        let (sub, params) = Self::get_sql_select(id, allow_expired);
        let rows = db.prepared(&format!("SELECT 1 WHERE (EXISTS ({sub}))"), &params).unwrap_or_default();
        match rows.first().and_then(|r| r.first()).map(|(_, v)| v) {
            Some(PhpValue::Int(1)) => true,
            Some(PhpValue::Str(s)) => s == "1",
            Some(PhpValue::Bool(b)) => *b,
            _ => false,
        }
    }

    /// isDatabaseReady()
    fn is_database_ready(&self) -> bool {
        let Some(db) = &self.db else { return false };
        MySQLSchemaManager::new(db).has_table(&Self::table_name())
    }
}

impl SessionHandlerInterface for DatabaseSessionHandler {
    fn open(&mut self, _path: &str, _name: &str) -> bool {
        // No action is required to open the session.
        true
    }

    fn close(&mut self) -> bool {
        // No action is required to close the session.
        true
    }

    fn destroy(&mut self, id: &str) -> bool {
        if !self.is_database_ready() {
            log_error("Could not remove session - database is not ready");
            return false;
        }
        let sql = format!("DELETE FROM {} WHERE ({} = ?)", symbol2sql(&Self::table_name()), symbol2sql("ID"));
        if let Some(db) = &self.db {
            let _ = db.prepared_exec(&sql, &[PhpValue::str(id)]);
        }
        true
    }

    fn gc(&mut self, _max_lifetime: i64) -> Option<i64> {
        if !self.is_database_ready() {
            log_error("Could not perform session garbage collecttion - database is not ready");
            return None;
        }
        let sql = format!("DELETE FROM {} WHERE ({} < ?)", symbol2sql(&Self::table_name()), symbol2sql("Expiry"));
        let db = self.db.as_ref()?;
        db.prepared_exec(&sql, &[PhpValue::Int(now_timestamp())]).ok().map(|(affected, _)| affected as i64)
    }

    fn read(&mut self, id: &str) -> Result<Option<Vec<u8>>, String> {
        AbstractSessionHandler::check_session_id(id)?;
        if !self.is_database_ready() {
            log_error("Could not read session - database is not ready");
            return Ok(None);
        }
        let (sql, params) = Self::get_sql_select(id, false);
        let rows = self.db.as_ref().map(|db| db.prepared(&sql, &params)).transpose().map_err(|e| e.to_string())?.unwrap_or_default();
        match rows.first() {
            None => Ok(Some(vec![])),
            Some(r) => Ok(Some(r.iter().find(|(k, _)| k == "Data").map(|(_, v)| v.to_php_string()).unwrap_or_default().into_bytes())),
        }
    }

    fn write(&mut self, id: &str, data: &[u8]) -> bool {
        if !self.is_database_ready() {
            log_error("Could not write session - database is not ready");
            return false;
        }
        let table = symbol2sql(&Self::table_name());
        let data = PhpValue::str(String::from_utf8_lossy(data));
        let expiry = PhpValue::Int(now_timestamp() + AbstractSessionHandler::get_lifetime());
        let (sql, params) = if self.session_exists(id, true) {
            (
                format!("UPDATE {table} SET {} = ?, {} = ? WHERE ({} = ?)", symbol2sql("Data"), symbol2sql("Expiry"), symbol2sql("ID")),
                vec![data, expiry, PhpValue::str(id)],
            )
        } else {
            (
                format!("INSERT INTO {table} ({}, {}, {}) VALUES (?, ?, ?)", symbol2sql("ID"), symbol2sql("Data"), symbol2sql("Expiry")),
                vec![PhpValue::str(id), data, expiry],
            )
        };
        if let Some(db) = &self.db {
            if let Err(e) = db.prepared_exec(&sql, &params) {
                log_error(&e);
            }
        }
        true
    }

    fn validate_id(&mut self, id: &str) -> bool {
        if !self.is_database_ready() {
            log_error("Could not validate session ID - database is not ready");
            return false;
        }
        self.session_exists(id, false)
    }

    fn update_timestamp(&mut self, id: &str, data: &[u8]) -> bool {
        // The logic for updating the timestamp ends up being effectively identical to just
        // writing the session - there's no optimisation to be made by using separate logic.
        self.write(id, data)
    }

    fn as_database_session_handler(&mut self) -> Option<&mut DatabaseSessionHandler> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_ready_without_a_database() {
        let mut h = DatabaseSessionHandler::with_store(None);
        assert_eq!(h.read("abcdefghijklmnopqrstuvwxyz"), Ok(None));
        assert!(!h.write("abcdefghijklmnopqrstuvwxyz", b"x"));
        assert!(h.read("x").is_err());
        assert_eq!(
            DatabaseSessionHandler::get_sql_select("i", true),
            ("SELECT \"Data\" FROM \"_sessions\" WHERE (\"ID\" = ?)".to_string(), vec![PhpValue::str("i")])
        );
    }
}
