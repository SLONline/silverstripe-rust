//! `SilverStripe\ORM\Connect\MySQLiConnector` – the mysqli connector of MySQLDatabase: a connection
//! (the mysql crate's in place of mysqli, with mysqli's errors as exceptions: PHP 8's default
//! MYSQLI_REPORT_ERROR | MYSQLI_REPORT_STRICT), plain queries as MySQLQuery, prepared ones as
//! MySQLStatement, and the errors of MySQL as DatabaseException, DuplicateEntryException or
//! GeneratedColumnValueException (throwRelevantError()).

use std::sync::LazyLock;

use mysql::prelude::Queryable;
use mysql::{ClientIdentity, Conn, OptsBuilder, SslOpts};
use regex::Regex;

use super::db_connector::{DBConnector, DbResult};
use super::my_sql_query::{Field, MySQLQuery, ResultHandle};
use super::my_sql_statement::{MySQLStatement, StatementHandle};
use super::query::Query;
use crate::core::config::config::Config;
use crate::core::environment::Environment;
use crate::dev::debug_view::E_USER_ERROR;
use crate::php_serialize::PhpValue;

/// MySQLiConnector::class
pub const MY_SQLI_CONNECTOR: &str = "SilverStripe\\ORM\\Connect\\MySQLiConnector";
/// MySQLDatabase::class (the connection charset and collation are its config)
const MY_SQL_DATABASE: &str = "SilverStripe\\ORM\\Connect\\MySQLDatabase";
/// mysqli_sql_exception
const MYSQLI_SQL_EXCEPTION: &str = "mysqli_sql_exception";
/// ini_get("mysqli.default_port")
const DEFAULT_PORT: u16 = 3306;

static DUPLICATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Duplicate entry '(?P<val>[^']*)' for key '?(?P<key>[^']+)'?").unwrap());
static GENERATED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"The value specified for generated column '(?P<col>[^']+)' in table '(?P<table>[^']+)' is not allowed").unwrap());

/// the last statement's error (mysqli_stmt::$error / $errno)
#[derive(Clone, Debug, Default)]
struct StatementError {
    error: String,
    errno: i64,
}

/// `SilverStripe\ORM\Connect\MySQLiConnector`: the MySQL connector (the `mysql` crate in place of mysqli).
#[derive(Default)]
pub struct MySQLiConnector {
    /// protected $dbConn (mysqli)
    db_conn: Option<Conn>,
    /// mysqli::$connect_error
    connect_error: Option<String>,
    /// mysqli::$error / $errno of the last call
    error: String,
    errno: i64,
    /// mysqli::$affected_rows of the last query
    affected: i64,
    /// protected $databaseName
    database_name: Option<String>,
    /// protected $lastStatement (its error)
    last_statement: Option<StatementError>,
}

/// a mysql crate error as mysqli reports it: its message and code (a client error as CR_* where
/// one fits)
fn mysql_error(e: &mysql::Error) -> (String, i64) {
    match e {
        mysql::Error::MySqlError(m) => (m.message.clone(), m.code as i64),
        mysql::Error::IoError(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => ("Connection refused".into(), 2002),
        mysql::Error::IoError(io) => (io.to_string(), 2002),
        mysql::Error::DriverError(d) => (d.to_string(), 2000),
        other => (other.to_string(), 2000),
    }
}

/// `constant($item)` of an SS_DATABASE_FLAGS entry (the MYSQLI_CLIENT_* flags)
fn client_flag(name: &str) -> Result<u32, String> {
    Ok(match name {
        "MYSQLI_CLIENT_FOUND_ROWS" => 2,
        "MYSQLI_CLIENT_NO_SCHEMA" => 16,
        "MYSQLI_CLIENT_COMPRESS" => 32,
        "MYSQLI_CLIENT_SSL_DONT_VERIFY_SERVER_CERT" => 64,
        "MYSQLI_CLIENT_IGNORE_SPACE" => 256,
        "MYSQLI_CLIENT_INTERACTIVE" => 1024,
        "MYSQLI_CLIENT_SSL" => 2048,
        "MYSQLI_CLIENT_SSL_VERIFY_SERVER_CERT" => 1 << 30,
        other => return Err(format!("Error: Undefined constant \"{other}\"")),
    })
}

/// `$parameters[$name]` (null when missing)
fn param<'a>(parameters: &'a [(String, PhpValue)], name: &str) -> Option<&'a PhpValue> {
    parameters.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// a value of mysqlnd's binary protocol: integers and floats native, a DATE as `Y-m-d`, the rest
/// a string
fn statement_value(v: mysql::Value, column_type: mysql::consts::ColumnType) -> PhpValue {
    use mysql::consts::ColumnType;
    match (v, column_type) {
        (mysql::Value::NULL, _) => PhpValue::Null,
        (mysql::Value::Int(i), _) => PhpValue::Int(i),
        (mysql::Value::UInt(u), _) => {
            if u > i64::MAX as u64 {
                PhpValue::Str(u.to_string())
            } else {
                PhpValue::Int(u as i64)
            }
        }
        (mysql::Value::Float(f), _) => PhpValue::Float(f as f64),
        (mysql::Value::Double(f), _) => PhpValue::Float(f),
        (mysql::Value::Bytes(b), _) => PhpValue::Str(String::from_utf8_lossy(&b).into_owned()),
        (mysql::Value::Date(y, m, d, ..), ColumnType::MYSQL_TYPE_DATE) => PhpValue::Str(format!("{y:04}-{m:02}-{d:02}")),
        (mysql::Value::Date(y, m, d, h, i, s, us), _) => {
            if us > 0 {
                PhpValue::Str(format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}.{us:06}"))
            } else {
                PhpValue::Str(format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}"))
            }
        }
        (mysql::Value::Time(neg, d, h, i, s, _), _) => PhpValue::Str(format!("{}{:02}:{i:02}:{s:02}", if neg { "-" } else { "" }, d * 24 + h as u32)),
    }
}

impl MySQLiConnector {
    /// A connector without a connection (connect() opens it).
    pub fn new() -> MySQLiConnector {
        MySQLiConnector::default()
    }

    /// the connection (an Error when connect() didn't make one)
    fn conn(&mut self, method: &str) -> DbResult<&mut Conn> {
        self.db_conn.as_mut().ok_or_else(|| format!("Error: Call to a member function {method}() on null"))
    }

    /// setLastStatement($statement)
    fn set_last_statement(&mut self, statement: Option<StatementError>) {
        self.last_statement = statement;
    }

    /// getLastErrorCode()
    pub fn get_last_error_code(&self) -> i64 {
        // Check if a statement was used for the most recent query
        if let Some(s) = self.last_statement.as_ref().filter(|s| s.errno != 0) {
            return s.errno;
        }
        self.errno
    }

    /// beforeQuery($sql)
    fn before_query(&mut self, _sql: &str) {
        // Clear the last statement
        self.set_last_statement(None);
    }

    /// parsePreparedParameters($parameters, &$blobs): the bind types ("i", "d", "s", "b") and the
    /// values; a blob is sent apart (its value null here). Err is the InvalidArgumentException of
    /// an unsupported type.
    pub fn parse_prepared_parameters(&self, parameters: &[PhpValue]) -> Result<(String, Vec<PhpValue>, Vec<(usize, PhpValue)>), String> {
        let mut types = String::new();
        let mut values = vec![];
        let mut blobs = vec![];
        for (index, value) in parameters.iter().enumerate() {
            let (php_type, mut value) = match value {
                // Allow overriding of parameter type using an associative array
                PhpValue::Array(_) => (
                    value.get("type").map(|t| t.to_php_string()).unwrap_or_default(),
                    value.get("value").cloned().unwrap_or(PhpValue::Null),
                ),
                PhpValue::Null => ("NULL".into(), PhpValue::Null),
                PhpValue::Bool(_) => ("boolean".into(), value.clone()),
                PhpValue::Int(_) => ("integer".into(), value.clone()),
                PhpValue::Float(_) => ("double".into(), value.clone()),
                PhpValue::Str(_) => ("string".into(), value.clone()),
                PhpValue::Object(..) => ("object".into(), value.clone()),
            };
            match php_type.as_str() {
                "boolean" | "integer" => types.push('i'),
                "float" | "double" => types.push('d'),
                "object" | "resource" | "string" | "NULL" => types.push('s'),
                "blob" => {
                    types.push('b');
                    // Blobs must be sent via send_long_data and set to null here
                    blobs.push((index, value));
                    value = PhpValue::Null;
                }
                _ => {
                    return Err(format!(
                        "InvalidArgumentException: Cannot bind parameter \"{}\" as it is an unsupported type ({php_type})",
                        value.to_php_string()
                    ))
                }
            }
            values.push(value);
        }
        Ok((types, values, blobs))
    }

    /// throwRelevantError(): a duplicate entry (1062, 1586) or a value for a generated column
    /// (3105) as their exceptions, anything else databaseError()
    fn throw_relevant_error(&self, message: &str, code: i64, error_level: i64, sql: Option<&str>, parameters: &[PhpValue]) -> DbResult<()> {
        if error_level == E_USER_ERROR {
            match code {
                1062 | 1586 => {
                    let c = DUPLICATE.captures(message);
                    // MySQL includes the table name in the key, but MariaDB doesn't
                    let key = c.as_ref().map(|c| c["key"].rsplit('.').next().unwrap_or("").to_string());
                    let val = c.as_ref().map(|c| c["val"].to_string());
                    return self.duplicate_entry_error(message, key.as_deref(), val.as_deref(), sql, parameters);
                }
                3105 => {
                    let c = GENERATED.captures(message);
                    let col = c.as_ref().map(|c| c["col"].to_string());
                    let table = c.as_ref().map(|c| c["table"].to_string());
                    return self.value_for_generated_column_error(message, col.as_deref(), table.as_deref(), sql, parameters);
                }
                _ => {}
            }
        }
        // Fallback on a generic database error
        self.database_error(message, error_level, sql, parameters)
    }

    /// the parameters for the mysql crate: the bound values by their types ("i" an integer, "d" a
    /// float, "s" a string or null)
    fn bound_params(types: &str, values: &[PhpValue]) -> mysql::Params {
        if values.is_empty() {
            return mysql::Params::Empty;
        }
        mysql::Params::Positional(
            values
                .iter()
                .zip(types.chars())
                .map(|(v, t)| match (v, t) {
                    (PhpValue::Null, _) => mysql::Value::NULL,
                    (v, 'i') => mysql::Value::Int(v.to_int()),
                    (v, 'd') => mysql::Value::Double(v.to_float()),
                    (v, _) => mysql::Value::Bytes(v.to_php_string().into_bytes()),
                })
                .collect(),
        )
    }
}

impl DBConnector for MySQLiConnector {
    fn class(&self) -> &'static str {
        MY_SQLI_CONNECTOR
    }

    /// connect($parameters, $selectDB = false): the connection (a failure is the
    /// mysqli_sql_exception mysqli throws), its charset and collation
    fn connect(&mut self, parameters: &[(String, PhpValue)], select_db: bool) -> DbResult<()> {
        // Normally $selectDB is set to false by the MySQLDatabase controller, as per convention
        let selected_db = param(parameters, "database").filter(|d| select_db && !d.is_empty()).map(|d| d.to_php_string());
        // Connection charset and collation
        let config = Config::for_class(MY_SQL_DATABASE);
        let conn_charset = config.get_string("connection_charset");
        let conn_collation = config.get_string("connection_collation");
        let socket = Environment::get_env("SS_DATABASE_SOCKET").filter(|s| !s.is_empty()).map(|s| s.to_php_string());
        let mut flags = 0u32;
        if let Some(f) = Environment::get_env("SS_DATABASE_FLAGS").filter(|f| !f.is_empty()) {
            for item in f.to_php_string().split(',') {
                flags |= client_flag(item.trim())?;
            }
        }
        // Set SSL parameters if they exist.
        // Must have both the SSL cert and key, or the common authority, or preferably all three.
        let path = |k: &str| param(parameters, k).filter(|v| !v.is_null()).map(|v| std::path::PathBuf::from(v.to_php_string()));
        let ssl = if (param(parameters, "ssl_key").is_some() && param(parameters, "ssl_cert").is_some()) || param(parameters, "ssl_ca").is_some() {
            // mysqli::ssl_set($key, $cert, $ca, dirname($ca), $cipher): the cipher list (ssl_cipher,
            // ssl_cipher_default) has no rustls counterpart; rustls negotiates its own suites
            let mut ssl = SslOpts::default().with_root_cert_path(path("ssl_ca"));
            if let (Some(key), Some(cert)) = (path("ssl_key"), path("ssl_cert")) {
                ssl = ssl.with_client_identity(Some(ClientIdentity::new(cert, key)));
            }
            // mysqlnd verifies the server certificate and its name unless
            // MYSQLI_CLIENT_SSL_DONT_VERIFY_SERVER_CERT is among the flags
            if flags & 64 != 0 {
                ssl = ssl.with_danger_accept_invalid_certs(true).with_danger_skip_domain_validation(true);
            }
            Some(ssl)
        } else {
            None
        };
        let use_ssl = ssl.is_some();
        let server = param(parameters, "server").map(|s| s.to_php_string()).unwrap_or_default();
        let port = param(parameters, "port").filter(|p| !p.is_empty()).map(|p| p.to_int() as u16).unwrap_or(DEFAULT_PORT);
        let mut opts = OptsBuilder::new()
            .user(param(parameters, "username").map(|u| u.to_php_string()))
            .pass(param(parameters, "password").map(|p| p.to_php_string()))
            .db_name(selected_db)
            .tcp_port(port)
            .additional_capabilities(mysql::consts::CapabilityFlags::from_bits_truncate(flags))
            .ssl_opts(ssl);
        // mysqli: "localhost" is the unix socket, any other host TCP
        opts = match (&socket, server.as_str()) {
            (Some(s), _) => opts.socket(Some(s.clone())).prefer_socket(true),
            (None, "localhost" | "") => opts.ip_or_hostname(Some("localhost")).prefer_socket(true),
            (None, host) => opts.ip_or_hostname(Some(host)).prefer_socket(false),
        };
        self.connect_error = None;
        match Conn::new(opts) {
            Ok(c) => self.db_conn = Some(c),
            Err(e) => {
                let (mut msg, _code) = mysql_error(&e);
                // a failed TLS handshake (mysqlnd: "Cannot connect to MySQL using SSL")
                if use_ssl && matches!(e, mysql::Error::TlsError(_) | mysql::Error::IoError(_) | mysql::Error::CodecError(_)) {
                    msg = "Cannot connect to MySQL using SSL".into();
                }
                self.connect_error = Some(msg.clone());
                self.db_conn = None;
                // real_connect() throws (mysqli_report() is not switched off)
                return Err(format!("{MYSQLI_SQL_EXCEPTION}: {msg}"));
            }
        }
        // Set charset and collation if given and not null. Can explicitly set to empty string to omit
        let charset = match param(parameters, "charset").filter(|c| !c.is_null()) {
            Some(c) => Some(c.to_php_string()),
            None => conn_charset,
        };
        if let Some(charset) = charset.filter(|c| !c.is_empty() && c != "0") {
            // mysqli::set_charset()
            let conn = self.conn("set_charset")?;
            if let Err(e) = conn.query_drop(format!("SET NAMES {charset}")) {
                return Err(format!("{MYSQLI_SQL_EXCEPTION}: {}", mysql_error(&e).0));
            }
        }
        let collation = match param(parameters, "collation").filter(|c| !c.is_null()) {
            Some(c) => Some(c.to_php_string()),
            None => conn_collation,
        };
        if let Some(collation) = collation.filter(|c| !c.is_empty() && c != "0") {
            let conn = self.conn("query")?;
            if let Err(e) = conn.query_drop(format!("SET collation_connection = {collation}")) {
                return Err(format!("{MYSQLI_SQL_EXCEPTION}: {}", mysql_error(&e).0));
            }
        }
        Ok(())
    }

    /// getVersion(): mysqli::$server_info
    fn get_version(&mut self) -> String {
        let Ok(conn) = self.conn("server_info") else { return String::new() };
        conn.query_first::<String, _>("SELECT VERSION()").ok().flatten().unwrap_or_else(|| {
            let (a, b, c) = conn.server_version();
            format!("{a}.{b}.{c}")
        })
    }

    /// escapeString($value): mysqli::real_escape_string() (backslash escapes)
    fn escape_string(&self, value: &str) -> String {
        super::my_sql_schema_manager::escape(value)
    }

    /// quoteString($value)
    fn quote_string(&self, value: &str) -> String {
        format!("'{}'", self.escape_string(value))
    }

    /// query($sql, $errorLevel = E_USER_ERROR): a MySQLQuery (without a result set for a statement
    /// that has none)
    fn query(&mut self, sql: &str, error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        self.before_query(sql);
        let conn = self.conn("query")?;
        let res = match conn.query_iter(sql) {
            Ok(mut result) => {
                let columns = result.columns().as_ref().to_vec();
                match result.by_ref().collect::<Result<Vec<mysql::Row>, _>>() {
                    Ok(rows) => Ok((columns, rows)),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        let affected = conn.affected_rows() as i64;
        match res {
            Ok((columns, rows)) => {
                self.error.clear();
                self.errno = 0;
                if columns.is_empty() {
                    self.affected = affected;
                    // Some non-select queries return true on success
                    return Ok(Some(Box::new(MySQLQuery::new(None))));
                }
                // mysqli::$affected_rows of a stored result set: its number of rows
                self.affected = rows.len() as i64;
                Ok(Some(Box::new(MySQLQuery::new(Some(ResultHandle::from_mysql(&columns, rows))))))
            }
            Err(e) => {
                let (msg, code) = mysql_error(&e);
                self.error = msg.clone();
                self.errno = code;
                self.affected = -1;
                self.throw_relevant_error(&msg, code, error_level, Some(sql), &[])?;
                Ok(None)
            }
        }
    }

    /// preparedQuery($sql, $parameters, $errorLevel = E_USER_ERROR): a MySQLStatement, or a
    /// MySQLQuery without a result for a statement that has none
    fn prepared_query(&mut self, sql: &str, parameters: &[PhpValue], error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        // Shortcut to basic query when not given parameters
        if parameters.is_empty() {
            return self.query(sql, error_level);
        }
        self.before_query(sql);
        // Type check, identify, and prepare parameters for passing to the statement bind function
        let (types, mut values, blobs) = self.parse_prepared_parameters(parameters)?;
        // send_long_data(): the blob is the value of its parameter
        for (index, blob) in blobs {
            values[index] = PhpValue::Str(blob.to_php_string());
        }
        let params = Self::bound_params(&types, &values);
        self.set_last_statement(Some(StatementError::default()));
        let conn = self.conn("stmt_init")?;
        let res = match conn.exec_iter(sql, params) {
            Ok(mut result) => {
                let columns = result.columns().as_ref().to_vec();
                match result.by_ref().collect::<Result<Vec<mysql::Row>, _>>() {
                    Ok(rows) => Ok((columns, rows)),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        let affected = conn.affected_rows() as i64;
        match res {
            Ok((columns, rows)) => {
                self.affected = affected;
                // Non-select queries will have no result data
                if columns.is_empty() {
                    // Replicate normal behaviour of ->query() on non-select calls
                    return Ok(Some(Box::new(MySQLQuery::new(None))));
                }
                let fields: Vec<Field> = columns.iter().map(|c| Field { name: c.name_str().into_owned(), type_: c.column_type() as u8 }).collect();
                let rows = rows
                    .into_iter()
                    .map(|r| r.unwrap().into_iter().zip(columns.iter()).map(|(v, c)| statement_value(v, c.column_type())).collect())
                    .collect();
                Ok(Some(Box::new(MySQLStatement::new(StatementHandle { fields, rows, pos: 0 }))))
            }
            Err(e) => {
                let (msg, code) = mysql_error(&e);
                self.set_last_statement(Some(StatementError { error: msg.clone(), errno: code }));
                self.affected = -1;
                // the mysqli_sql_exception of prepare() / execute(), with the parameters as given
                self.throw_relevant_error(&msg, code, error_level, Some(sql), parameters)?;
                Ok(None)
            }
        }
    }

    /// selectDatabase($name): mysqli::select_db() (a missing database is the mysqli_sql_exception)
    fn select_database(&mut self, name: &str) -> DbResult<bool> {
        let conn = self.conn("select_db")?;
        match conn.select_db(name) {
            Ok(()) => {
                self.database_name = Some(name.to_string());
                Ok(true)
            }
            Err(e) => {
                let (msg, code) = mysql_error(&e);
                self.error = msg.clone();
                self.errno = code;
                Err(format!("{MYSQLI_SQL_EXCEPTION}: {msg}"))
            }
        }
    }

    fn get_selected_database(&self) -> Option<String> {
        self.database_name.clone()
    }

    fn unload_database(&mut self) {
        self.database_name = None;
    }

    /// isActive(): a selected database and a connection without a connect error
    fn is_active(&self) -> bool {
        self.database_name.as_deref().is_some_and(|d| !d.is_empty() && d != "0") && self.db_conn.is_some() && self.connect_error.is_none()
    }

    fn affected_rows(&self) -> i64 {
        self.affected
    }

    /// getGeneratedID($table): mysqli::$insert_id
    fn get_generated_id(&self, _table: &str) -> i64 {
        self.db_conn.as_ref().map(|c| c.last_insert_id() as i64).unwrap_or(0)
    }

    /// getLastError(): the last statement's error, else the connection's
    fn get_last_error(&self) -> String {
        if let Some(s) = self.last_statement.as_ref().filter(|s| !s.error.is_empty()) {
            return s.error.clone();
        }
        self.error.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::connect::database_exception::{DATABASE_EXCEPTION, DUPLICATE_ENTRY_EXCEPTION, GENERATED_COLUMN_VALUE_EXCEPTION};

    #[test]
    fn prepared_parameters() {
        let c = MySQLiConnector::new();
        let blob = PhpValue::Array(vec![("type".into(), PhpValue::str("blob")), ("value".into(), PhpValue::str("xyz"))].into_iter().map(|(k, v): (String, PhpValue)| (crate::php_serialize::Key::Str(k), v)).collect());
        let (types, values, blobs) = c.parse_prepared_parameters(&[PhpValue::Int(1), PhpValue::Bool(true), PhpValue::Float(1.5), PhpValue::str("a"), PhpValue::Null, blob]).unwrap();
        assert_eq!(types, "iidssb");
        assert_eq!(values[5], PhpValue::Null);
        assert_eq!(blobs, vec![(5, PhpValue::str("xyz"))]);
        let bad = PhpValue::Array(vec![(crate::php_serialize::Key::Str("type".into()), PhpValue::str("array")), (crate::php_serialize::Key::Str("value".into()), PhpValue::str("v"))]);
        assert_eq!(c.parse_prepared_parameters(&[bad]).unwrap_err(), "InvalidArgumentException: Cannot bind parameter \"v\" as it is an unsupported type (array)");
    }

    #[test]
    fn relevant_errors() {
        let c = MySQLiConnector::new();
        let e = c.throw_relevant_error("Duplicate entry 'a' for key 'T.K'", 1062, E_USER_ERROR, None, &[]).unwrap_err();
        assert_eq!(e, format!("{DUPLICATE_ENTRY_EXCEPTION}: Duplicate entry 'a' for key 'T.K'"));
        let e = c.throw_relevant_error("The value specified for generated column 'G' in table 'T' is not allowed.", 3105, E_USER_ERROR, None, &[]).unwrap_err();
        assert!(e.starts_with(GENERATED_COLUMN_VALUE_EXCEPTION));
        let e = c.throw_relevant_error("Table 'x' doesn't exist", 1146, E_USER_ERROR, Some("SELECT 1"), &[]).unwrap_err();
        assert!(e.starts_with(&format!("{DATABASE_EXCEPTION}: Couldn't run query:")));
        assert_eq!(c.throw_relevant_error("x", 1062, 0, None, &[]), Ok(()));
    }

    #[test]
    fn without_connection() {
        let mut c = MySQLiConnector::new();
        assert_eq!(c.query("SELECT 1", E_USER_ERROR).err().unwrap(), "Error: Call to a member function query() on null");
        assert!(!c.is_active());
        assert_eq!(c.quote_string("a'b\\"), "'a\\'b\\\\'");
        assert_eq!(client_flag("MYSQLI_CLIENT_COMPRESS"), Ok(32));
    }
}
