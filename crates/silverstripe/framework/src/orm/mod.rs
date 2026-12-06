//! ORM / DB access – MySQL connection pool and query helpers (sea-query → SQL), and the
//! SilverStripe\ORM classes (DataObject, DataObjectSchema, DataList, Hierarchy, FieldType).

pub mod cms_previewable;
pub mod connect;
pub mod data_list;
pub mod data_query;
pub mod data_object;
pub mod data_object_schema;
pub mod data_object_interface;
pub mod data_object_view;
pub mod data_query_manipulator;
pub mod eager_loaded_list;
pub mod db;
pub mod field_type;
pub mod filters;
pub mod has_many_list;
pub mod hierarchy;
pub mod polymorphic_has_many_list;
pub mod many_many_list;
pub mod many_many_through_list;
pub mod many_many_through_query_manipulator;
pub mod queries;
pub mod relation;
pub mod relation_list;
pub mod template_field_methods;
pub mod unique_key;
pub mod unsaved_relation_list;
pub mod versioned_archive;

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use mysql::prelude::Queryable;
use crate::php_serialize::PhpValue;
use mysql::{Opts, OptsBuilder, Pool, PoolConstraints, PoolOpts, PooledConn, Row};
use sea_query::{MysqlQueryBuilder, SelectStatement};

/// MySQL connection settings (the `SS_DATABASE_*` environment variables in PHP).
#[derive(Clone, Debug)]
pub struct DbConfig {
    /// server host name or IP
    pub host: String,
    /// TCP port
    pub port: u16,
    /// user name
    pub user: String,
    /// password
    pub pass: String,
    /// database name
    pub name: String,
}

/// A MySQL connection pool (2..`max` connections); panics when the database is unreachable.
pub fn pool(cfg: &DbConfig, max: usize) -> Pool {
    try_pool(cfg, max).expect("cannot connect to MySQL")
}

/// pool() without the panic: None when the database is unreachable
pub fn try_pool(cfg: &DbConfig, max: usize) -> Option<Pool> {
    let opts = OptsBuilder::new()
        .ip_or_hostname(Some(cfg.host.clone()))
        .tcp_port(cfg.port)
        .user(Some(cfg.user.clone()))
        .pass(Some(cfg.pass.clone()))
        .db_name(Some(cfg.name.clone()))
        .prefer_socket(false)
        .pool_opts(PoolOpts::default().with_constraints(PoolConstraints::new(2, max).unwrap()))
        // SilverStripe MySQLDatabase connects with utf8mb4 and ANSI sql_mode
        .init(vec!["SET NAMES utf8mb4", "SET sql_mode = 'ANSI'"]);
    Pool::new(Opts::from(opts)).ok()
}

/// Run a SELECT built with sea-query (values inlined & escaped by the MySQL builder).
pub fn select(conn: &mut PooledConn, q: &SelectStatement) -> Vec<Row> {
    let sql = q.to_string(MysqlQueryBuilder);
    conn.query(sql).unwrap_or_else(|e| {
        eprintln!("SQL error: {e}");
        vec![]
    })
}

/// Column `col` of `row` as an integer; 0 when missing, NULL or not convertible.
pub fn get_i64(row: &Row, col: &str) -> i64 {
    row.get_opt::<Option<i64>, _>(col).and_then(|r| r.ok()).flatten().unwrap_or(0)
}

/// Column `col` of `row` as a string; None when missing or NULL.
pub fn get_str(row: &Row, col: &str) -> Option<String> {
    row.get_opt::<Option<String>, _>(col).and_then(|r| r.ok()).flatten()
}

/// Run an INSERT/UPDATE/DELETE; returns the last insert id
pub fn exec(conn: &mut PooledConn, sql: &str) -> Option<u64> {
    match conn.query_drop(sql) {
        Ok(()) => Some(conn.last_insert_id()),
        Err(e) => {
            eprintln!("SQL error: {e}");
            None
        }
    }
}

thread_local! {
    /// DBDatetime::$mock_now set by withFixedNow()
    static MOCK_NOW: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// DBDatetime::now() as stored by PHP (date.timezone = UTC)
pub fn db_now() -> String {
    MOCK_NOW.with(|m| m.borrow().clone()).unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string())
}

/// DBDatetime::set_mock_now($datetime)
pub fn set_mock_now(now: &str) {
    MOCK_NOW.with(|m| *m.borrow_mut() = Some(now.to_string()));
}

/// DBDatetime::clear_mock_now()
pub fn clear_mock_now() {
    MOCK_NOW.with(|m| *m.borrow_mut() = None);
}

/// DBDatetime::withFixedNow($time, $callback): run with now() fixed, then restore the previous value
pub fn with_fixed_now<R>(now: &str, f: impl FnOnce() -> R) -> R {
    let prev = MOCK_NOW.with(|m| m.replace(Some(now.to_string())));
    let r = f();
    MOCK_NOW.with(|m| *m.borrow_mut() = prev);
    r
}

/// Versioned::DRAFT / Versioned::LIVE – the reading stage of a request (the versioned crate
/// decides it; the ORM only needs the table suffix)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// `Versioned::DRAFT` ("Stage"): the base tables.
    Draft,
    /// `Versioned::LIVE` ("Live"): the `_Live` tables.
    Live,
}

impl Stage {
    /// table suffix
    pub fn suffix(self) -> &'static str {
        match self {
            Stage::Draft => "",
            Stage::Live => "_Live",
        }
    }

    /// the stage name (Versioned::DRAFT = "Stage", Versioned::LIVE = "Live")
    pub fn name(self) -> &'static str {
        match self {
            Stage::Draft => "Stage",
            Stage::Live => "Live",
        }
    }

    /// ReadingMode::validateStage(): "Stage" or "Live"
    pub fn from_name(name: &str) -> Option<Stage> {
        match name {
            "Stage" => Some(Stage::Draft),
            "Live" => Some(Stage::Live),
            _ => None,
        }
    }
}

thread_local! {
    /// the DataStores entered on this thread (DataStore::enter), innermost last: what code without a store
    /// argument (template lookups of a DataObject / DataList) reads, like PHP's global DB connection
    static CURRENT_STORES: RefCell<Vec<*const DataStore>> = const { RefCell::new(Vec::new()) };
}

/// Registered by DataStore::enter(); removes the store when dropped, so the pointer is valid while it is listed
pub struct CurrentStoreGuard<'a> {
    store: *const DataStore,
    _store: std::marker::PhantomData<&'a DataStore>,
}

impl Drop for CurrentStoreGuard<'_> {
    fn drop(&mut self) {
        CURRENT_STORES.with(|c| {
            let mut c = c.borrow_mut();
            if let Some(i) = c.iter().rposition(|p| *p == self.store) {
                c.remove(i);
            }
        });
    }
}

/// Per-request data access with the same identity caches the PHP ORM keeps for one request.
/// Modules keep their own per-request caches in it (`DataStore::cache::<T>()`).
pub struct DataStore {
    /// project root (assets live in `public/assets`)
    pub base_path: std::path::PathBuf,
    /// Versioned reading stage
    pub stage: Stage,
    /// Security::getCurrentUser() with its permission codes
    pub viewer: Option<Rc<crate::security::Member>>,
    /// SecurityToken value from the session (for logout links)
    pub security_id: Option<String>,
    /// Director::host() of the request (None: `localhost`, as for CLI scripts)
    pub host: Option<String>,
    /// Versioned::set_stage() during a write (withVersionedMode restores it); None = `stage`
    stage_override: Cell<Option<Stage>>,
    /// the reading mode `Archive.<date>.<stage>` (`?archiveDate=`): reads of versioned tables at that date
    archive: RefCell<Option<versioned_archive::ArchiveMode>>,
    conn: RefCell<PooledConn>,
    caches: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
}

impl DataStore {
    /// make this the current store of the thread while the guard lives
    pub fn enter(&self) -> CurrentStoreGuard<'_> {
        CURRENT_STORES.with(|c| c.borrow_mut().push(self as *const DataStore));
        CurrentStoreGuard { store: self, _store: std::marker::PhantomData }
    }

    /// run with the current store (the innermost entered one); None when no store is entered
    pub fn with_current<R>(f: impl FnOnce(&DataStore) -> R) -> Option<R> {
        let p = CURRENT_STORES.with(|c| c.borrow().last().copied())?;
        // SAFETY: the pointer is listed only while its CurrentStoreGuard (borrowing the store) lives
        Some(f(unsafe { &*p }))
    }

    /// A store on `conn` reading the Live stage, with no viewer, host or archive date set.
    pub fn new(conn: PooledConn, base_path: std::path::PathBuf) -> Self {
        DataStore {
            base_path,
            stage: Stage::Live,
            viewer: None,
            security_id: None,
            host: None,
            stage_override: Cell::new(None),
            archive: RefCell::new(None),
            conn: RefCell::new(conn),
            caches: RefCell::new(HashMap::new()),
        }
    }

    /// Versioned::get_stage(): the current reading stage
    pub fn get_stage(&self) -> Stage {
        self.stage_override.get().unwrap_or(self.stage)
    }

    /// Versioned::set_stage()
    pub fn set_stage(&self, stage: Stage) {
        self.stage_override.set(Some(stage));
    }

    /// Versioned::withVersionedMode(): run `f`, then restore the reading mode
    pub fn with_versioned_mode<R>(&self, f: impl FnOnce() -> R) -> R {
        let orig = self.stage_override.get();
        let r = f();
        self.stage_override.set(orig);
        r
    }

    /// `Versioned::set_reading_mode('Archive.<date>.<stage>')`
    pub fn set_archive_mode(&self, mode: Option<versioned_archive::ArchiveMode>) {
        *self.archive.borrow_mut() = mode;
    }

    /// the archive reading mode (Versioned::current_archived_date() / current_archived_stage())
    /// (none while set_stage() overrides the reading mode)
    pub fn archive_mode(&self) -> Option<versioned_archive::ArchiveMode> {
        if self.stage_override.get().is_some() {
            return None;
        }
        self.archive.borrow().clone()
    }

    /// a SELECT in the archive reading mode (not while a write sets the stage: withVersionedMode)
    fn archived_sql(&self, sql: String) -> String {
        let Some(mode) = self.archive.borrow().clone() else { return sql };
        if self.stage_override.get().is_some() {
            return sql;
        }
        let tables = self.versioned_tables();
        versioned_archive::rewrite(&sql, &tables, &mode)
    }

    fn versioned_tables(&self) -> Rc<versioned_archive::VersionedTables> {
        #[derive(Default)]
        struct Cache(RefCell<Option<Rc<versioned_archive::VersionedTables>>>);
        let cache = self.cache::<Cache>();
        if let Some(t) = cache.0.borrow().as_ref() {
            return t.clone();
        }
        let rows: Vec<(String, String)> = self
            .conn
            .borrow_mut()
            .query_map(
                "SELECT TABLE_NAME, COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME, ORDINAL_POSITION",
                |(t, c): (String, String)| (t, c),
            )
            .unwrap_or_default();
        let t = Rc::new(versioned_archive::VersionedTables::load(&rows));
        *cache.0.borrow_mut() = Some(t.clone());
        t
    }

    /// SELECT rows for a model
    pub fn rows(&self, q: &SelectStatement) -> Vec<Row> {
        if self.archive.borrow().is_some() {
            let sql = self.archived_sql(q.to_string(MysqlQueryBuilder));
            return self.conn.borrow_mut().query(sql).unwrap_or_else(|e| {
                eprintln!("SQL error: {e}");
                vec![]
            });
        }
        select(&mut self.conn.borrow_mut(), q)
    }

    /// INSERT/UPDATE/DELETE built with sea-query; returns the insert id
    pub fn exec(&self, sql: String) -> Option<u64> {
        exec(&mut self.conn.borrow_mut(), &sql)
    }

    /// A parameterised query (MySQLiConnector::preparedQuery): rows with native types like mysqlnd
    /// returns them for prepared statements (ints as int, datetimes and decimals as string)
    pub fn prepared(&self, sql: &str, params: &[PhpValue]) -> Result<Vec<Vec<(String, PhpValue)>>, String> {
        let sql = self.archived_sql(sql.to_string());
        if std::env::var_os("SS_RUST_DEBUG_SQL").is_some() {
            eprintln!("SQL {sql} {params:?}");
        }
        let mut conn = self.conn.borrow_mut();
        let rows: Vec<Row> = conn.exec(&sql, to_params(params)).map_err(|e| db_error(&e, &sql, params))?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let cols = r.columns();
                r.unwrap()
                    .into_iter()
                    .zip(cols.iter())
                    .map(|(v, c)| {
                        // MySQLStatement: a DECIMAL column comes back as a float
                        let v = match (v, c.column_type()) {
                            (mysql::Value::Bytes(b), mysql::consts::ColumnType::MYSQL_TYPE_NEWDECIMAL | mysql::consts::ColumnType::MYSQL_TYPE_DECIMAL) => {
                                PhpValue::Float(String::from_utf8_lossy(&b).parse().unwrap_or(0.0))
                            }
                            (v, _) => from_mysql(v),
                        };
                        (c.name_str().into_owned(), v)
                    })
                    .collect()
            })
            .collect())
    }

    /// DB::query() (MySQLiConnector::query): a plain text-protocol query; every value comes back as a
    /// string or NULL like mysqli returns them. Returns (rows, affected rows).
    pub fn query(&self, sql: &str) -> Result<(Vec<Vec<(String, PhpValue)>>, u64), String> {
        let mut conn = self.conn.borrow_mut();
        let rows: Vec<Row> = conn.query(sql).map_err(|e| db_error(&e, sql, &[]))?;
        let affected = conn.affected_rows();
        Ok((
            rows.into_iter()
                .map(|r| {
                    let cols = r.columns();
                    r.unwrap()
                        .into_iter()
                        .zip(cols.iter())
                        .map(|(v, c)| (c.name_str().into_owned(), from_mysql(v)))
                        .collect()
                })
                .collect(),
            affected,
        ))
    }

    /// MySQLiConnector::query() as a MySQLQuery: the text-protocol result set (none for a statement
    /// without one, mysqli's `true`)
    pub fn mysql_query(&self, sql: &str) -> Result<connect::my_sql_query::MySQLQuery, String> {
        use mysql::prelude::Queryable;
        let mut conn = self.conn.borrow_mut();
        let mut result = conn.query_iter(sql).map_err(|e| db_error(&e, sql, &[]))?;
        let columns = result.columns().as_ref().to_vec();
        if columns.is_empty() {
            return Ok(connect::my_sql_query::MySQLQuery::new(None));
        }
        let rows = result.by_ref().collect::<Result<Vec<Row>, _>>().map_err(|e| db_error(&e, sql, &[]))?;
        Ok(connect::my_sql_query::MySQLQuery::new(Some(connect::my_sql_query::ResultHandle::from_mysql(&columns, rows))))
    }

    /// MySQLiConnector::preparedQuery() as a MySQLStatement: the binary-protocol rows with mysqlnd's
    /// types (a DATE column as `Y-m-d`)
    pub fn mysql_statement(&self, sql: &str, params: &[PhpValue]) -> Result<connect::my_sql_statement::MySQLStatement, String> {
        use connect::my_sql_query::Field;
        use mysql::prelude::Queryable;
        let mut conn = self.conn.borrow_mut();
        let mut result = conn.exec_iter(sql, to_params(params)).map_err(|e| db_error(&e, sql, params))?;
        let columns = result.columns().as_ref().to_vec();
        let rows = result.by_ref().collect::<Result<Vec<Row>, _>>().map_err(|e| db_error(&e, sql, params))?;
        let fields: Vec<Field> = columns.iter().map(|c| Field { name: c.name_str().into_owned(), type_: c.column_type() as u8 }).collect();
        let rows = rows
            .into_iter()
            .map(|r| {
                r.unwrap()
                    .into_iter()
                    .zip(columns.iter())
                    .map(|(v, c)| match (v, c.column_type()) {
                        (mysql::Value::Date(y, m, d, ..), mysql::consts::ColumnType::MYSQL_TYPE_DATE) => PhpValue::Str(format!("{y:04}-{m:02}-{d:02}")),
                        (v, _) => from_mysql(v),
                    })
                    .collect()
            })
            .collect();
        Ok(connect::my_sql_statement::MySQLStatement::new(connect::my_sql_statement::StatementHandle { fields, rows, pos: 0 }))
    }

    /// A parameterised INSERT/UPDATE/DELETE; returns (affected rows, generated id)
    pub fn prepared_exec(&self, sql: &str, params: &[PhpValue]) -> Result<(u64, u64), String> {
        let mut conn = self.conn.borrow_mut();
        conn.exec_drop(sql, to_params(params)).map_err(|e| db_error(&e, sql, params))?;
        Ok((conn.affected_rows(), conn.last_insert_id()))
    }

    /// The per-request cache of a module (created on first use)
    pub fn cache<T: Default + 'static>(&self) -> Rc<T> {
        let id = TypeId::of::<T>();
        if let Some(c) = self.caches.borrow().get(&id) {
            if let Ok(c) = c.clone().downcast::<T>() {
                return c;
            }
        }
        let c = Rc::new(T::default());
        self.caches.borrow_mut().insert(id, c.clone());
        c
    }

    /// `$table` many_many join rows (e.g. ViewerGroups / ViewerMembers) of a record
    pub fn join_ids(&self, table: &str, owner_col: &str, id: i64, col: &str) -> Vec<i64> {
        let q = sea_query::Query::select()
            .column(sea_query::Alias::new(col))
            .from(sea_query::Alias::new(table))
            .and_where(sea_query::ExprTrait::eq(sea_query::Expr::col(sea_query::Alias::new(owner_col)), id))
            .to_owned();
        self.rows(&q).iter().map(|r| get_i64(r, col)).collect()
    }

    /// InheritedPermissions checks shared by SiteTree::canView() and SiteConfig::canViewPages()
    pub fn can_view_type(&self, ty: &str, table: &str, owner_col: &str, id: i64) -> bool {
        let Some(m) = &self.viewer else { return false };
        match ty {
            "LoggedInUsers" => m.id > 0,
            "OnlyTheseUsers" => m.in_groups(&self.join_ids(&format!("{table}_ViewerGroups"), owner_col, id, "GroupID")),
            "OnlyTheseMembers" => self.join_ids(&format!("{table}_ViewerMembers"), owner_col, id, "MemberID").contains(&m.id),
            _ => false,
        }
    }
}

/// MySQLiConnector::throwRelevantError(): the error as "<exception class>: <message>"
fn db_error(e: &mysql::Error, sql: &str, params: &[PhpValue]) -> String {
    connect::database_exception::DatabaseException::from_mysql_error(e, Some(sql), params).to_error_string()
}

fn to_params(params: &[PhpValue]) -> mysql::Params {
    if params.is_empty() {
        return mysql::Params::Empty;
    }
    mysql::Params::Positional(
        params
            .iter()
            .map(|p| match p {
                PhpValue::Null => mysql::Value::NULL,
                PhpValue::Bool(b) => mysql::Value::Int(*b as i64),
                PhpValue::Int(i) => mysql::Value::Int(*i),
                PhpValue::Float(f) => mysql::Value::Double(*f),
                other => mysql::Value::Bytes(other.to_php_string().into_bytes()),
            })
            .collect(),
    )
}

fn from_mysql(v: mysql::Value) -> PhpValue {
    match v {
        mysql::Value::NULL => PhpValue::Null,
        mysql::Value::Int(i) => PhpValue::Int(i),
        mysql::Value::UInt(u) => PhpValue::Int(u as i64),
        mysql::Value::Float(f) => PhpValue::Float(f as f64),
        mysql::Value::Double(f) => PhpValue::Float(f),
        mysql::Value::Bytes(b) => PhpValue::Str(String::from_utf8_lossy(&b).into_owned()),
        mysql::Value::Date(y, m, d, h, i, s, _) => {
            PhpValue::Str(format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}"))
        }
        mysql::Value::Time(neg, d, h, i, s, _) => {
            PhpValue::Str(format!("{}{:02}:{i:02}:{s:02}", if neg { "-" } else { "" }, d * 24 + h as u32))
        }
    }
}
