//! `SilverStripe\ORM\DB` (framework/src/ORM/DB.php) – the global database facade: the named connections (primary, replicas,
//! made lazily from their configs), the query helpers and the schema shortcuts. The ORM itself runs
//! on the request's `DataStore`; what else stays global (per thread) is the output state of a schema
//! update: where `DB::alteration_message()` writes, whether it is quiet and whether it runs on the
//! CLI (Director::is_cli()).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use regex::Regex;

use crate::core::environment::Environment;
use crate::orm::connect::database::{ConnectorRc, Database, Manipulation};
use crate::orm::connect::db_connector::{DBConnector, DbResult};
use crate::orm::connect::db_query_builder::{DBQueryBuilder, SQLQueryRef};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, IndexReq, IndexSpec};
use crate::orm::connect::my_sql_database::MySQLDatabase;
use crate::orm::connect::my_sqli_connector::MySQLiConnector;
use crate::orm::connect::query::Query;
use crate::php_serialize::PhpValue;

/// DB::CONN_DYNAMIC: the primary, or a replica when replicas are configured
pub const CONN_DYNAMIC: &str = "dynamic";
/// DB::CONN_PRIMARY
pub const CONN_PRIMARY: &str = "primary";
/// DB::MAX_REPLICAS
pub const MAX_REPLICAS: i64 = 99;
/// DB::USE_ANSI_SQL
pub const USE_ANSI_SQL: bool = true;
/// DB::ALT_DB_KEY: the session key of the alternative database name
pub const ALT_DB_KEY: &str = "alternativeDatabaseName";

/// a database config: `['type' => ..., 'server' => ..., 'database' => ...]`
pub type DatabaseConfig = Vec<(String, PhpValue)>;

/// the session of the current request, for the alternative database name: whether it is started
/// and the value of ALT_DB_KEY
#[derive(Clone, Debug, Default)]
pub struct AltDbSession {
    /// whether the session is started
    pub started: bool,
    /// the session value of `ALT_DB_KEY`
    pub value: Option<String>,
}

/// the static properties of DB
#[derive(Default)]
struct DbState {
    connections: HashMap<String, Rc<dyn Database>>,
    configs: Vec<(String, DatabaseConfig)>,
    last_query: Option<String>,
    last_connection_name: String,
    connection_attempted: bool,
    must_use_primary: bool,
    with_primary_count: i64,
    replica_config_key: String,
    /// `Injector::inst()->get(HTTPRequest::class)->getSession()`: None without a request
    session: Option<AltDbSession>,
}

static REPLICA_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^replica_[0-9]+$").unwrap());
static ESCAPED_BACKSLASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\\\").unwrap());

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
    static CLI: Cell<bool> = const { Cell::new(false) };
    static SINK: RefCell<Option<Box<dyn FnMut(&str)>>> = const { RefCell::new(None) };
    static STATE: RefCell<DbState> = RefCell::new(DbState::default());
}

fn state<R>(f: impl FnOnce(&mut DbState) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// a call on a missing connection (`DB::get_conn()` is null)
fn no_conn(method: &str) -> String {
    format!("Error: Call to a member function {method}() on null")
}

/// Write raw output (PHP `echo`): to the installed sink, else stdout
pub fn echo(s: &str) {
    let done = SINK.with(|k| {
        if let Some(f) = k.borrow_mut().as_mut() {
            f(s);
            true
        } else {
            false
        }
    });
    if !done {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(s.as_bytes());
        let _ = out.flush();
    }
}

/// Collect everything `echo()` writes while `f` runs (an HTTP response body)
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, String) {
    let buf = std::rc::Rc::new(RefCell::new(String::new()));
    let b2 = buf.clone();
    let prev = SINK.with(|k| k.borrow_mut().replace(Box::new(move |s: &str| b2.borrow_mut().push_str(s))));
    let r = f();
    SINK.with(|k| *k.borrow_mut() = prev);
    let s = buf.borrow().clone();
    (r, s)
}

/// `SilverStripe\ORM\DB`: static database facade (connections, queries, schema shortcuts).
pub struct DB;

impl DB {
    /// DB::quiet()
    pub fn quiet(quiet: bool) {
        QUIET.with(|q| q.set(quiet));
    }

    /// Whether `DB::quiet()` suppresses alteration messages on this thread.
    pub fn is_quiet() -> bool {
        QUIET.with(|q| q.get())
    }

    /// Director::is_cli() for this thread (sake sets it)
    pub fn set_cli(cli: bool) {
        CLI.with(|c| c.set(cli));
    }

    /// Director::is_cli() as set by `set_cli()` for this thread.
    pub fn is_cli() -> bool {
        CLI.with(|c| c.get())
    }

    /// DB::alteration_message() → DBSchemaManager::alterationMessage()
    pub fn alteration_message(message: &str, ty: &str) {
        if Self::is_quiet() {
            return;
        }
        if Self::is_cli() {
            let sign = match ty {
                "created" | "changed" | "repaired" => '+',
                "obsolete" | "deleted" => '-',
                "notice" => '*',
                "error" => '!',
                _ => ' ',
            };
            echo(&format!("  {sign} {}\n", strip_tags(message)));
        } else {
            let class = match ty {
                "created" => "success",
                "obsolete" | "error" | "deleted" => "error",
                "notice" => "warning",
                "changed" | "repaired" => "info",
                _ => "",
            };
            echo(&format!("<li class=\"{class}\">{message}</li>"));
        }
    }

    /// DB::placeholders() of a count (the count of an array)
    pub fn placeholders(n: usize) -> String {
        vec!["?"; n].join(", ")
    }

    /// DB::placeholders($input, $join = ', '): None for 0 placeholders or an input neither an
    /// array nor numeric
    pub fn placeholders_join(input: &PhpValue, join: &str) -> Option<String> {
        let number = match input {
            PhpValue::Array(a) => a.len() as i64,
            v if v.is_numeric() => v.to_int(),
            _ => return None,
        };
        if number == 0 {
            return None;
        }
        Some(vec!["?"; number.max(0) as usize].join(join))
    }

    /// DB::set_conn($connection, $name)
    pub fn set_conn(connection: Rc<dyn Database>, name: &str) {
        state(|s| s.connections.insert(name.into(), connection));
    }

    /// DB::get_conn($name = DB::CONN_DYNAMIC): the connection, made from its config when there is
    /// one
    pub fn get_conn(name: &str) -> DbResult<Option<Rc<dyn Database>>> {
        let name = if name == CONN_DYNAMIC { Self::get_dynamic_connection_name("")? } else { name.to_string() };
        if let Some(conn) = state(|s| s.connections.get(&name).cloned()) {
            state(|s| s.last_connection_name = name.clone());
            return Ok(Some(conn));
        }
        // lazy connect
        match Self::get_config(&name) {
            Some(config) if !config.is_empty() => Self::connect(config, &name).map(Some),
            _ => Ok(None),
        }
    }

    /// DB::willUsePrimary()
    pub fn will_use_primary() -> bool {
        state(|s| s.must_use_primary || s.with_primary_count > 0) || !Self::has_replica_config()
    }

    /// DB::setMustUsePrimary()
    pub fn set_must_use_primary() {
        state(|s| s.must_use_primary = true);
    }

    /// DB::withPrimary($callback)
    pub fn with_primary<R>(callback: impl FnOnce() -> R) -> R {
        state(|s| s.with_primary_count += 1);
        let result = callback();
        state(|s| s.with_primary_count -= 1);
        result
    }

    /// DB::get_schema($name): the schema manager of the connection, for the callback; false
    /// without a connection
    pub fn with_schema(name: &str, f: &mut dyn FnMut(&mut dyn DBSchemaManager)) -> DbResult<bool> {
        match Self::get_conn(name)? {
            Some(connection) => {
                connection.with_schema_manager(f);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// `DB::get_schema()->...`: an Error without a connection
    fn schema<R: Default>(method: &str, mut f: impl FnMut(&mut dyn DBSchemaManager) -> R) -> DbResult<R> {
        let mut result = R::default();
        if !Self::with_schema(CONN_DYNAMIC, &mut |sm| result = f(sm))? {
            return Err(no_conn(method));
        }
        Ok(result)
    }

    /// DB::build_sql($expression, &$parameters, $name): the SQL and its parameters; None (and no
    /// parameters) without a connection
    pub fn build_sql(expression: SQLQueryRef<'_>, name: &str) -> DbResult<Option<(String, Vec<PhpValue>)>> {
        if Self::get_conn(name)?.is_none() {
            return Ok(None);
        }
        DBQueryBuilder::build_sql(expression)
    }

    /// DB::get_connector($name)
    pub fn get_connector(name: &str) -> DbResult<Option<ConnectorRc>> {
        Ok(Self::get_conn(name)?.and_then(|c| c.get_connector()))
    }

    /// the session of the current request (the HTTP layer sets it; None without a request)
    pub fn set_session(session: Option<AltDbSession>) {
        state(|s| s.session = session);
    }

    /// the session of the current request
    pub fn session() -> Option<AltDbSession> {
        state(|s| s.session.clone())
    }

    /// DB::set_alternative_database_name($name = null)
    pub fn set_alternative_database_name(name: Option<&str>) -> DbResult<()> {
        if !crate::core::config::config::Config::for_class(DB_CLASS).get_bool("alternative_database_enabled") {
            return Ok(());
        }
        if crate::control::director::Director::is_cli() {
            return Ok(());
        }
        let name = name.filter(|n| !n.is_empty() && *n != "0");
        if let Some(name) = name {
            if !Self::valid_alternative_database_name(Some(name)) {
                return Err(format!("InvalidArgumentException: Invalid alternative database name: \"{name}\""));
            }
        }
        state(|s| {
            if let Some(session) = s.session.as_mut() {
                // Session::set() / clear() start the session data
                session.value = name.map(String::from);
            }
        });
        Ok(())
    }

    /// DB::get_alternative_database_name(): Err(false) when disabled, on the CLI or not valid,
    /// Ok(None) without a request or session, Ok(Some(name)) otherwise
    pub fn get_alternative_database_name() -> Result<Option<String>, bool> {
        if !crate::core::config::config::Config::for_class(DB_CLASS).get_bool("alternative_database_enabled") {
            return Err(false);
        }
        if crate::control::director::Director::is_cli() {
            return Err(false);
        }
        let Some(session) = Self::session() else {
            return Ok(None);
        };
        if !session.started {
            return Ok(None);
        }
        if Self::valid_alternative_database_name(session.value.as_deref()) {
            return Ok(session.value);
        }
        Err(false)
    }

    /// DB::valid_alternative_database_name($name): `<prefix>tmpdb` and seven digits, never on live
    pub fn valid_alternative_database_name(name: Option<&str>) -> bool {
        let Some(name) = name.filter(|n| !n.is_empty() && *n != "0") else {
            return false;
        };
        if crate::control::director::Director::is_live() {
            return false;
        }
        let prefix = Environment::get_env("SS_DATABASE_PREFIX").map(|v| v.to_php_string()).filter(|p| !p.is_empty() && p != "0").unwrap_or_else(|| "ss_".into());
        let pattern = format!("^{}tmpdb\\d{{7}}$", prefix).to_lowercase();
        match Regex::new(&pattern) {
            Ok(re) => re.is_match(name),
            Err(_) => false,
        }
    }

    /// DB::connect($databaseConfig, $label = DB::CONN_DYNAMIC): the database of the config's type,
    /// connected
    pub fn connect(mut database_config: DatabaseConfig, label: &str) -> DbResult<Rc<dyn Database>> {
        let label = if label == CONN_DYNAMIC { Self::get_dynamic_connection_name("")? } else { label.to_string() };
        // This is used by the "testsession" module to test up a test session using an alternative name
        if let Ok(Some(name)) = Self::get_alternative_database_name() {
            match database_config.iter_mut().find(|(k, _)| k == "database") {
                Some(slot) => slot.1 = PhpValue::Str(name),
                None => database_config.push(("database".into(), PhpValue::Str(name))),
            }
        }
        let db_class = database_config.iter().find(|(k, _)| k == "type").map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
        let Some(db_class) = db_class else {
            return Err("InvalidArgumentException: DB::connect: Not passed a valid database config".into());
        };
        state(|s| s.connection_attempted = true);
        let conn: Rc<dyn Database> = match db_class.to_php_string().trim_start_matches('\\') {
            "MySQLDatabase" | "SilverStripe\\ORM\\Connect\\MySQLDatabase" => MySQLDatabase::create(),
            other => return Err(format!("Error: Class \"{other}\" not found")),
        };
        Self::set_conn(conn.clone(), &label);
        conn.connect(&database_config)?;
        state(|s| s.last_connection_name = label);
        Ok(conn)
    }

    /// DB::setConfig($databaseConfig, $name = DB::CONN_PRIMARY)
    pub fn set_config(database_config: DatabaseConfig, name: &str) {
        state(|s| match s.configs.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = database_config,
            None => s.configs.push((name.into(), database_config)),
        });
    }

    /// DB::getConfig($name = DB::CONN_PRIMARY)
    pub fn get_config(name: &str) -> Option<DatabaseConfig> {
        state(|s| s.configs.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()))
    }

    /// DB::hasConfig($name = DB::CONN_PRIMARY)
    pub fn has_config(name: &str) -> bool {
        state(|s| s.configs.iter().any(|(n, _)| n == name))
    }

    /// DB::getReplicaConfigKey($replica): `replica_01`
    pub fn get_replica_config_key(replica: i64) -> String {
        let len = MAX_REPLICAS.to_string().len();
        format!("replica_{replica:0>len$}")
    }

    /// DB::hasReplicaConfig()
    pub fn has_replica_config() -> bool {
        state(|s| s.configs.iter().any(|(k, _)| REPLICA_KEY.is_match(k)))
    }

    /// DB::connection_attempted()
    pub fn connection_attempted() -> bool {
        state(|s| s.connection_attempted)
    }

    /// DB::$lastQuery
    pub fn last_query() -> Option<String> {
        state(|s| s.last_query.clone())
    }

    /// DB::query($sql, $errorLevel = E_USER_ERROR)
    pub fn query(sql: &str, error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        state(|s| s.last_query = Some(sql.into()));
        let name = Self::get_dynamic_connection_name(sql)?;
        Self::get_conn(&name)?.ok_or_else(|| no_conn("query"))?.query(sql, error_level)
    }

    /// DB::inline_parameters($sql, $parameters): the parameters put into the `?` placeholders
    /// outside string literals (quoted when there is a connection)
    pub fn inline_parameters(sql: &str, parameters: &[PhpValue]) -> String {
        let segments: Vec<&str> = sql.split('?').collect();
        let mut joined = String::new();
        let mut in_string = false;
        let num_segments = segments.len();
        let mut parameters = parameters.iter();
        for (i, segment) in segments.iter().enumerate() {
            joined.push_str(segment);
            if i == num_segments - 1 {
                break;
            }
            // check string escape on previous fragment: remove escaped backslashes, count the quotes
            let input = ESCAPED_BACKSLASHES.replace_all(segment, "");
            let total_quotes = input.matches('\'').count() as i64;
            let escaped_quotes = input.matches("\\'").count() as i64;
            if (total_quotes - escaped_quotes) % 2 != 0 {
                in_string = !in_string;
            }
            if in_string {
                // Literal question mark
                joined.push('?');
                continue;
            }
            let mut next = parameters.next().cloned().unwrap_or(PhpValue::Null);
            if let PhpValue::Array(_) = next {
                if let Some(v) = next.get("value").filter(|v| !v.is_null()).cloned() {
                    next = v;
                }
            }
            let value = match &next {
                PhpValue::Bool(b) => if *b { "1".into() } else { "0".into() },
                PhpValue::Int(i) => i.to_string(),
                v if Self::has_conn() => crate::core::convert::raw2sql(&v.to_php_string(), true),
                v => v.to_php_string(),
            };
            joined.push_str(&value);
        }
        joined
    }

    /// `DB::get_conn() !== null` (without connecting)
    fn has_conn() -> bool {
        Self::get_conn(CONN_DYNAMIC).ok().flatten().is_some()
    }

    /// DB::prepared_query($sql, $parameters, $errorLevel = E_USER_ERROR)
    pub fn prepared_query(sql: &str, parameters: &[PhpValue], error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        state(|s| s.last_query = Some(sql.into()));
        let name = Self::get_dynamic_connection_name(sql)?;
        Self::get_conn(&name)?.ok_or_else(|| no_conn("preparedQuery"))?.prepared_query(sql, parameters, error_level)
    }

    /// DB::manipulate($manipulation) on the request's DataStore (the ORM's connection)
    pub fn manipulate(ds: &crate::orm::DataStore, manipulation: &Manipulation) -> Result<(), String> {
        crate::orm::connect::database::manipulate(ds, manipulation)
    }

    /// DB::get_generated_id($table)
    pub fn get_generated_id(table: &str) -> DbResult<i64> {
        Self::get_conn(CONN_DYNAMIC)?.ok_or_else(|| no_conn("getGeneratedID"))?.get_generated_id(table)
    }

    /// DB::is_active()
    pub fn is_active() -> DbResult<bool> {
        match Self::get_conn(CONN_DYNAMIC)? {
            Some(conn) => conn.is_active(),
            None => Ok(false),
        }
    }

    /// DB::create_database($database)
    pub fn create_database(database: &str) -> DbResult<bool> {
        Self::get_conn(CONN_DYNAMIC)?.ok_or_else(|| no_conn("selectDatabase"))?.select_database(database, true, Some(crate::dev::debug_view::E_USER_ERROR))
    }

    /// DB::create_table($table, $fields, $indexes, $options)
    pub fn create_table(table: &str, fields: &[(String, String)], indexes: &[(String, IndexSpec)], options: Option<&str>) -> DbResult<()> {
        Self::schema("createTable", |sm| sm.create_table(table, fields, indexes, options))
    }

    /// DB::create_field($table, $field, $spec)
    pub fn create_field(table: &str, field: &str, spec: &str) -> DbResult<()> {
        Self::schema("createField", |sm| sm.create_field(table, field, spec))
    }

    /// DB::require_table($table, $fieldSchema, $indexSchema, $hasAutoIncPK, $options)
    pub fn require_table(table: &str, field_schema: &[(String, String)], index_schema: &[(String, IndexReq)], has_auto_inc_pk: bool, options: Option<String>) -> DbResult<()> {
        Self::schema("requireTable", |sm| crate::orm::connect::db_schema_manager::require_table(sm, table, field_schema, index_schema, has_auto_inc_pk, options.clone()))
    }

    /// DB::require_field($table, $field, $spec)
    pub fn require_field(table: &str, field: &str, spec: &FieldSpec) -> DbResult<()> {
        Self::schema("requireField", |sm| sm.require_field(table, field, spec))
    }

    /// DB::require_index($table, $index, $spec)
    pub fn require_index(table: &str, index: &str, spec: &IndexSpec) -> DbResult<()> {
        Self::schema("requireIndex", |sm| sm.require_index(table, index, spec))
    }

    /// DB::dont_require_table($table)
    pub fn dont_require_table(table: &str) -> DbResult<()> {
        Self::schema("dontRequireTable", |sm| sm.dont_require_table(table))
    }

    /// DB::dont_require_field($table, $fieldName)
    pub fn dont_require_field(table: &str, field_name: &str) -> DbResult<()> {
        Self::schema("dontRequireField", |sm| sm.dont_require_field(table, field_name))
    }

    /// DB::check_and_repair_table($table)
    pub fn check_and_repair_table(table: &str) -> DbResult<bool> {
        Self::schema("checkAndRepairTable", |sm| sm.check_and_repair_table(table))
    }

    /// DB::affected_rows()
    pub fn affected_rows() -> DbResult<i64> {
        Self::get_conn(CONN_DYNAMIC)?.ok_or_else(|| no_conn("affectedRows"))?.affected_rows()
    }

    /// DB::table_list(): lower case name => name
    pub fn table_list() -> DbResult<Vec<(String, String)>> {
        Self::schema("tableList", |sm| sm.table_list())
    }

    /// DB::field_list($table)
    pub fn field_list(table: &str) -> DbResult<Vec<(String, String)>> {
        Self::schema("fieldList", |sm| sm.field_list(table))
    }

    /// DB::getDynamicConnectionName($sql = ''): the primary, or a (random, then fixed) replica for
    /// a query that is not mutable
    fn get_dynamic_connection_name(sql: &str) -> DbResult<String> {
        if Self::will_use_primary() {
            return Ok(CONN_PRIMARY.into());
        }
        if Self::is_mutable_sql(sql) {
            state(|s| s.must_use_primary = true);
            return Ok(CONN_PRIMARY.into());
        }
        let key = state(|s| s.replica_config_key.clone());
        if !key.is_empty() {
            return Ok(key);
        }
        let name = Self::get_random_replica_config_key()?;
        state(|s| s.replica_config_key = name.clone());
        Ok(name)
    }

    /// DB::isMutableSql($sql): the primary's connector (MySQLiConnector) decides
    fn is_mutable_sql(sql: &str) -> bool {
        MySQLiConnector::new().is_query_mutable(sql)
    }

    /// DB::getRandomReplicaConfigKey()
    fn get_random_replica_config_key() -> DbResult<String> {
        let mut replica_numbers = vec![];
        for i in 1..=MAX_REPLICAS {
            if !Self::has_config(&Self::get_replica_config_key(i)) {
                break;
            }
            replica_numbers.push(i);
        }
        if replica_numbers.is_empty() {
            return Err("RuntimeException: No replica configurations found".into());
        }
        // rand(0, count - 1)
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0));
        let index = (h.finish() % replica_numbers.len() as u64) as usize;
        Ok(Self::get_replica_config_key(replica_numbers[index]))
    }
}

/// DB::class
pub const DB_CLASS: &str = "SilverStripe\\ORM\\DB";

/// strip_tags() for the simple markup alteration messages use
pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_parameters() {
        let p = [PhpValue::Int(5), PhpValue::Bool(true), PhpValue::Str("a'b".into())];
        assert_eq!(DB::inline_parameters("SELECT ? , '?', ?, ?", &p), "SELECT 5 , '?', 1, a'b");
        assert_eq!(DB::inline_parameters("x = 'it\\'s ?' AND y = ?", &[PhpValue::Int(2)]), "x = 'it\\'s ?' AND y = 2");
    }

    #[test]
    fn placeholders_and_replicas() {
        assert_eq!(DB::placeholders_join(&PhpValue::Int(3), ","), Some("?,?,?".into()));
        assert_eq!(DB::placeholders_join(&PhpValue::Int(0), ","), None);
        assert_eq!(DB::placeholders_join(&PhpValue::Str("x".into()), ","), None);
        assert_eq!(DB::get_replica_config_key(1), "replica_01");
        assert!(!DB::has_replica_config());
        DB::set_config(vec![("type".into(), PhpValue::Str("MySQLDatabase".into()))], "replica_01");
        assert!(DB::has_replica_config());
        assert_eq!(DB::get_random_replica_config_key().unwrap(), "replica_01");
        assert!(DB::with_primary(DB::will_use_primary));
    }
}
