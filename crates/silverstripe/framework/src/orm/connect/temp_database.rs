//! `SilverStripe\ORM\Connect\TempDatabase` – a throwaway database for tests: built with the schema of
//! every DataObject class, used in transactions, cleared, and dropped again.
//!
//! The database statements (CREATE / DROP DATABASE) hold the lock file tools/mysql-locked.sh uses, so they
//! never run at the same time as another worktree's DDL. Transactions nest with savepoints (MySQL's
//! NestedTransactionManager). `on_db_reset` hooks: no Rust class has one.

use std::fs::OpenOptions;

use super::db_schema_manager::DBSchemaManager;
use super::my_sql_schema_manager::MySQLSchemaManager;
use super::table_builder::TableBuilder;
use crate::core::class_info::ClassInfo;
use crate::core::environment::Environment;
use crate::orm::data_object_schema::DATA_OBJECT;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// TempDatabase::class
pub const CLASS: &str = "SilverStripe\\ORM\\Connect\\TempDatabase";

/// TempDatabase.teardown_on_exit
pub const TEARDOWN_ON_EXIT: bool = true;

/// the lock file of tools/mysql-locked.sh
const DDL_LOCK: &str = "/tmp/ss-rust-mysql-ddl.lock";

/// runs a database statement holding the DDL lock
fn with_ddl_lock<R>(f: impl FnOnce() -> R) -> R {
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(DDL_LOCK);
    let locked = file.as_ref().map(|f| f.lock().is_ok()).unwrap_or(false);
    let r = f();
    if locked {
        if let Ok(f) = &file {
            let _ = f.unlock();
        }
    }
    r
}

/// rand($min, $max): from the clock and the process id (no crate of its own)
fn rand_int(min: u64, max: u64) -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    min + h.finish() % (max - min + 1)
}

/// `SilverStripe\ORM\Connect\TempDatabase`: a temporary test database.
#[derive(Default)]
pub struct TempDatabase {
    skipped_exception: Option<String>,
    /// transactionDepth() of the connection
    transaction_depth: usize,
}

impl TempDatabase {
    /// A TempDatabase not yet built.
    pub fn new() -> TempDatabase {
        TempDatabase::default()
    }

    fn prefix() -> String {
        match Environment::get_env("SS_DATABASE_PREFIX") {
            Some(PhpValue::Str(s)) if !s.is_empty() && s != "0" => s,
            _ => "ss_".into(),
        }
    }

    /// isDBTemp($name): `<prefix>tmpdb_<time>_<rand>`
    pub fn is_db_temp(name: &str) -> bool {
        let re = regex::RegexBuilder::new(&format!("^{}tmpdb_[0-9]+_[0-9]+$", regex::escape(&Self::prefix()))).case_insensitive(true).build().unwrap();
        re.is_match(name)
    }

    /// isUsed(): the selected database is a temporary one
    pub fn is_used(&self, ds: &DataStore) -> bool {
        Self::is_db_temp(&MySQLSchemaManager::new(ds).get_selected_database())
    }

    /// supportsTransactions()
    pub fn supports_transactions(&self) -> bool {
        true
    }

    /// startTransaction()
    pub fn start_transaction(&mut self, ds: &DataStore) {
        let sql = if self.transaction_depth == 0 { "START TRANSACTION".to_string() } else { format!("SAVEPOINT \"nesting{}\"", self.transaction_depth) };
        if ds.query(&sql).is_ok() {
            self.transaction_depth += 1;
        }
    }

    /// rollbackTransaction(): false without an open transaction or when the rollback fails
    pub fn rollback_transaction(&mut self, ds: &DataStore) -> bool {
        if self.transaction_depth == 0 {
            return false;
        }
        self.transaction_depth -= 1;
        let sql = if self.transaction_depth == 0 { "ROLLBACK".to_string() } else { format!("ROLLBACK TO SAVEPOINT \"nesting{}\"", self.transaction_depth) };
        ds.query(&sql).is_ok()
    }

    /// kill(): the temporary database dropped
    pub fn kill(&mut self, ds: &DataStore) {
        if !self.is_used(ds) {
            return;
        }
        // Rollback any transactions (note: Success ignored)
        self.rollback_transaction(ds);
        let mut sm = MySQLSchemaManager::new(ds);
        let db_name = sm.get_selected_database();
        if !sm.database_exists(&db_name) {
            return;
        }
        // Some extensions calls reset_db_schema() and then on_db_reset (none in the port)
        with_ddl_lock(|| sm.drop_database(&db_name));
        self.transaction_depth = 0;
    }

    /// clearAllData(): every table emptied (MySQLDatabase::clearTable(): DELETE, ANALYZE, auto increment
    /// reset)
    pub fn clear_all_data(&mut self, ds: &DataStore) {
        if !self.is_used(ds) {
            return;
        }
        let mut sm = MySQLSchemaManager::new(ds);
        let db = sm.get_selected_database();
        for (_, table) in sm.table_list() {
            let _ = ds.query(&format!("DELETE FROM \"{table}\""));
            let _ = ds.query(&format!("ANALYZE TABLE \"{table}\""));
            let auto_increment = ds
                .prepared("SELECT \"AUTO_INCREMENT\" FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?", &[PhpValue::Str(db.clone()), PhpValue::Str(table.clone())])
                .ok()
                .and_then(|r| r.first().and_then(|row| row.first()).and_then(|(_, v)| v.as_number()))
                .unwrap_or(0.0);
            if auto_increment > 1.0 {
                let _ = ds.query(&format!("ALTER TABLE \"{table}\" AUTO_INCREMENT = 1"));
            }
        }
    }

    /// build(): a new temporary database selected on the connection, with the schema; its name
    pub fn build(&mut self, ds: &DataStore) -> String {
        let prefix = Self::prefix();
        let mut sm = MySQLSchemaManager::new(ds);
        let dbname = loop {
            let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let name = format!("{prefix}tmpdb_{time}_{}", rand_int(1000000, 9999999)).to_lowercase();
            if !sm.database_exists(&name) {
                break name;
            }
        };
        // selectDatabase($dbname, true): created, then used
        with_ddl_lock(|| sm.create_database(&dbname));
        let _ = ds.query(&format!("USE \"{dbname}\""));
        self.transaction_depth = 0;
        self.reset_db_schema(ds, &[]);
        dbname
    }

    /// rebuildTables(): the tables of every DataObject class (the extra test classes are PHP classes)
    fn rebuild_tables(&mut self, ds: &DataStore, _extra_data_objects: &[String]) -> Result<(), String> {
        let mut data_classes = ClassInfo::subclasses_for(DATA_OBJECT, true);
        if !data_classes.is_empty() {
            data_classes.remove(0);
        }
        let mut sm = MySQLSchemaManager::new(ds);
        crate::orm::db::DB::quiet(true);
        TableBuilder::build_tables(ds, &mut sm, &data_classes, true, false);
        crate::orm::db::DB::quiet(false);
        Ok(())
    }

    /// deleteAll(): every temporary database dropped
    pub fn delete_all(&mut self, ds: &DataStore) {
        let mut sm = MySQLSchemaManager::new(ds);
        for db_name in sm.database_list() {
            if Self::is_db_temp(&db_name) {
                with_ddl_lock(|| sm.drop_database(&db_name));
                crate::orm::db::DB::alteration_message(&format!("Dropped database \"{db_name}\""), "deleted");
            }
        }
    }

    /// resetDBSchema($extraDataObjects): the tables rebuilt; on a database error once more in a new
    /// database
    pub fn reset_db_schema(&mut self, ds: &DataStore, extra_data_objects: &[String]) {
        if !self.is_used(ds) {
            return;
        }
        if let Err(e) = self.rebuild_tables(ds, extra_data_objects) {
            // Only allow one retry
            if self.skipped_exception.as_deref() == Some(e.as_str()) {
                panic!("{e}");
            }
            self.skipped_exception = Some(e);
            self.kill(ds);
            self.build(ds);
            let _ = self.rebuild_tables(ds, extra_data_objects);
            self.skipped_exception = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_names() {
        assert!(TempDatabase::is_db_temp("ss_tmpdb_1733300000_1234567"));
        assert!(TempDatabase::is_db_temp("SS_TMPDB_1_2"));
        assert!(!TempDatabase::is_db_temp("ss_rust_wt5"));
    }

    /// build, a row in a rolled back transaction, clearAllData, kill (on a temporary database of the
    /// server, never on an existing one)
    #[test]
    #[ignore]
    fn temp_database_lifecycle() {
        let _lock = crate::core::config::config::Config::test_lock();
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: "ss_rust_wt5".into() };
        let pool = crate::orm::pool(&cfg, 2);
        let ds = DataStore::new(pool.get_conn().unwrap(), std::path::PathBuf::from("."));
        let mut t = TempDatabase::new();
        assert!(!t.is_used(&ds));
        let name = t.build(&ds);
        println!("built {name}");
        assert!(t.is_used(&ds));
        if let Ok(out) = std::env::var("TDB_DUMP") {
            let rows = ds.prepared("SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME, COLUMN_NAME", &[PhpValue::Str(name.clone())]).unwrap();
            let text: String = rows.iter().map(|r| r.iter().map(|(_, v)| match v { PhpValue::Null => "NULL".to_string(), PhpValue::Str(s) => s.clone(), PhpValue::Int(i) => i.to_string(), v => format!("{v:?}") }).collect::<Vec<_>>().join("|") + "\n").collect();
            std::fs::write(out, text).unwrap();
        }
        let mut sm = MySQLSchemaManager::new(&ds);
        assert!(sm.has_table("Member") && sm.has_table("Group"));
        t.start_transaction(&ds);
        ds.query("INSERT INTO \"Group\" (\"Title\") VALUES ('tx')").unwrap();
        assert!(t.rollback_transaction(&ds));
        let count = |ds: &DataStore| ds.query("SELECT COUNT(*) FROM \"Group\"").unwrap().0[0][0].1.as_number().unwrap();
        assert_eq!(count(&ds), 0.0);
        ds.query("INSERT INTO \"Group\" (\"Title\") VALUES ('kept')").unwrap();
        t.clear_all_data(&ds);
        assert_eq!(count(&ds), 0.0);
        t.kill(&ds);
        assert!(!MySQLSchemaManager::new(&ds).database_exists(&name));
    }
}
