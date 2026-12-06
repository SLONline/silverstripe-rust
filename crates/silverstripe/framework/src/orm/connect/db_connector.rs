//! `SilverStripe\ORM\Connect\DBConnector` – the database connector a Database runs its queries
//! through: the abstract methods are the trait's required ones (MySQLiConnector implements them),
//! the error helpers and the query classification are its provided methods.
//!
//! A thrown exception is an `Err("<exception class>: <message>")` (as the DataStore returns them,
//! [`DatabaseException::to_error_string`]); a `user_error()` of a lower level is written to stderr.

use std::sync::LazyLock;

use regex::Regex;

use super::database_exception::{DatabaseException, DATABASE_EXCEPTION, DUPLICATE_ENTRY_EXCEPTION, GENERATED_COLUMN_VALUE_EXCEPTION};
use super::query::Query;
use crate::core::config::config::Config;
use crate::dev::debug_view::E_USER_ERROR;
use crate::php_serialize::PhpValue;
use crate::view::parsers::sql_formatter::SQLFormatter;

/// DBConnector::class
pub const DB_CONNECTOR: &str = "SilverStripe\\ORM\\Connect\\DBConnector";

/// the leading comments isQueryType() skips (`/* … */` blocks and `-- …` lines)
static LEADING_COMMENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)^(?:\s*(?:/\*.*?\*/|--[^\r\n]*(?:\r\n|\r|\n|$)))+").unwrap());
/// `/^(?<operation>\w+)\b/`
static OPERATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?P<operation>\w+)\b").unwrap());

/// `"Couldn't run query:\n\n<formatted sql>\n\n<msg>"` when there is a query
fn with_query(msg: &str, sql: Option<&str>) -> String {
    match sql {
        Some(sql) if !sql.is_empty() && sql != "0" => format!("Couldn't run query:\n\n{}\n\n{msg}", SQLFormatter.format_plain(sql)),
        _ => msg.to_string(),
    }
}

/// a database error as a value: the result of a query, a thrown exception (Err) or nothing (a
/// user_error of a lower level, or none at all)
pub type DbResult<T> = Result<T, String>;

/// `SilverStripe\ORM\Connect\DBConnector`: the abstract connector a Database runs its queries through.
pub trait DBConnector {
    /// static::class (the class its config is read from)
    fn class(&self) -> &'static str {
        DB_CONNECTOR
    }

    /// databaseError($msg, $errorLevel = E_USER_ERROR, $sql = null, $parameters = []): an
    /// E_USER_ERROR throws a DatabaseException, a lower level is a user_error(), level 0 nothing
    fn database_error(&self, msg: &str, error_level: i64, sql: Option<&str>, parameters: &[PhpValue]) -> DbResult<()> {
        // Prevent errors when error checking is set at zero level
        if error_level == 0 {
            return Ok(());
        }
        let msg = with_query(msg, sql);
        if error_level == E_USER_ERROR {
            let e = DatabaseException {
                class: DATABASE_EXCEPTION,
                message: msg,
                sql: sql.map(String::from),
                parameters: parameters.to_vec(),
                key_name: None,
                duplicated_value: None,
                column: None,
                table: None,
            };
            return Err(e.to_error_string());
        }
        // user_error($msg, $errorLevel)
        eprintln!("{msg}");
        Ok(())
    }

    /// duplicateEntryError(): throws a DuplicateEntryException
    fn duplicate_entry_error(&self, msg: &str, key_name: Option<&str>, duplicated_value: Option<&str>, sql: Option<&str>, parameters: &[PhpValue]) -> DbResult<()> {
        let e = DatabaseException {
            class: DUPLICATE_ENTRY_EXCEPTION,
            message: with_query(msg, sql),
            sql: sql.map(String::from),
            parameters: parameters.to_vec(),
            key_name: key_name.map(String::from),
            duplicated_value: duplicated_value.map(String::from),
            column: None,
            table: None,
        };
        Err(e.to_error_string())
    }

    /// valueForGeneratedColumnError(): throws a GeneratedColumnValueException
    fn value_for_generated_column_error(&self, msg: &str, column: Option<&str>, table: Option<&str>, sql: Option<&str>, parameters: &[PhpValue]) -> DbResult<()> {
        let e = DatabaseException {
            class: GENERATED_COLUMN_VALUE_EXCEPTION,
            message: with_query(msg, sql),
            sql: sql.map(String::from),
            parameters: parameters.to_vec(),
            key_name: None,
            duplicated_value: None,
            column: column.map(String::from),
            table: table.map(String::from),
        };
        Err(e.to_error_string())
    }

    /// isQueryMutable($sql): a write or a DDL operation
    fn is_query_mutable(&self, sql: &str) -> bool {
        let config = Config::for_class(self.class());
        let mut operations = config.get_strings("write_operations");
        operations.extend(config.get_strings("ddl_operations"));
        self.is_query_type(sql, &operations)
    }

    /// isQueryDDL($sql)
    fn is_query_ddl(&self, sql: &str) -> bool {
        let operations = Config::for_class(self.class()).get_strings("ddl_operations");
        self.is_query_type(sql, &operations)
    }

    /// isQueryWrite($sql)
    fn is_query_write(&self, sql: &str) -> bool {
        let operations = Config::for_class(self.class()).get_strings("write_operations");
        self.is_query_type(sql, &operations)
    }

    /// isQueryType($sql, $type): the first word after any leading comments, lower case, is one of
    /// the operations
    fn is_query_type(&self, sql: &str, types: &[String]) -> bool {
        let sql = trim_php(sql);
        let sql = LEADING_COMMENTS.replace(sql, "");
        let sql = sql.trim_start_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
        let Some(m) = OPERATION.captures(sql) else {
            return false;
        };
        let operation = m["operation"].to_lowercase();
        types.iter().any(|t| *t == operation)
    }

    /// parameterValues($parameters): the values of the parameters (an `['type', 'value']` array
    /// gives its value)
    fn parameter_values(&self, parameters: &[PhpValue]) -> Vec<PhpValue> {
        parameters
            .iter()
            .map(|p| match p {
                PhpValue::Array(_) => p.get("value").cloned().unwrap_or(PhpValue::Null),
                v => v.clone(),
            })
            .collect()
    }

    /// connect($parameters, $selectDB = false)
    fn connect(&mut self, parameters: &[(String, PhpValue)], select_db: bool) -> DbResult<()>;

    /// getVersion()
    fn get_version(&mut self) -> String;

    /// escapeString($value)
    fn escape_string(&self, value: &str) -> String;

    /// quoteString($value)
    fn quote_string(&self, value: &str) -> String;

    /// query($sql, $errorLevel = E_USER_ERROR): None after an error of a lower level
    fn query(&mut self, sql: &str, error_level: i64) -> DbResult<Option<Box<dyn Query>>>;

    /// preparedQuery($sql, $parameters, $errorLevel = E_USER_ERROR)
    fn prepared_query(&mut self, sql: &str, parameters: &[PhpValue], error_level: i64) -> DbResult<Option<Box<dyn Query>>>;

    /// selectDatabase($name)
    fn select_database(&mut self, name: &str) -> DbResult<bool>;

    /// getSelectedDatabase()
    fn get_selected_database(&self) -> Option<String>;

    /// unloadDatabase()
    fn unload_database(&mut self);

    /// getLastError()
    fn get_last_error(&self) -> String;

    /// getGeneratedID($table)
    fn get_generated_id(&self, table: &str) -> i64;

    /// affectedRows()
    fn affected_rows(&self) -> i64;

    /// isActive()
    fn is_active(&self) -> bool;
}

/// trim() of PHP (" \t\n\r\0\x0B")
pub(crate) fn trim_php(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct C;
    impl DBConnector for C {
        fn connect(&mut self, _: &[(String, PhpValue)], _: bool) -> DbResult<()> {
            Ok(())
        }
        fn get_version(&mut self) -> String {
            String::new()
        }
        fn escape_string(&self, v: &str) -> String {
            v.into()
        }
        fn quote_string(&self, v: &str) -> String {
            v.into()
        }
        fn query(&mut self, _: &str, _: i64) -> DbResult<Option<Box<dyn Query>>> {
            Ok(None)
        }
        fn prepared_query(&mut self, _: &str, _: &[PhpValue], _: i64) -> DbResult<Option<Box<dyn Query>>> {
            Ok(None)
        }
        fn select_database(&mut self, _: &str) -> DbResult<bool> {
            Ok(true)
        }
        fn get_selected_database(&self) -> Option<String> {
            None
        }
        fn unload_database(&mut self) {}
        fn get_last_error(&self) -> String {
            String::new()
        }
        fn get_generated_id(&self, _: &str) -> i64 {
            0
        }
        fn affected_rows(&self) -> i64 {
            0
        }
        fn is_active(&self) -> bool {
            false
        }
    }

    #[test]
    fn query_type() {
        let c = C;
        let w: Vec<String> = ["insert", "update", "delete", "replace"].map(String::from).to_vec();
        assert!(c.is_query_type("  INSERT INTO x", &w));
        assert!(c.is_query_type("/* Query executed from x */\nUPDATE \"T\" SET", &w));
        assert!(c.is_query_type("-- a\n  -- b\r\nDELETE FROM x", &w));
        assert!(!c.is_query_type("SELECT 1", &w));
        assert!(!c.is_query_type("insertx", &w));
        assert!(!c.is_query_type("", &w));
    }

    #[test]
    fn errors() {
        let c = C;
        assert_eq!(c.database_error("x", 0, None, &[]), Ok(()));
        assert_eq!(c.database_error("boom", E_USER_ERROR, None, &[]), Err(format!("{DATABASE_EXCEPTION}: boom")));
        let e = c.database_error("boom", E_USER_ERROR, Some("SELECT 1"), &[]).unwrap_err();
        assert!(e.starts_with(&format!("{DATABASE_EXCEPTION}: Couldn't run query:\n\n")));
        assert!(c.duplicate_entry_error("d", Some("K"), Some("v"), None, &[]).unwrap_err().starts_with(DUPLICATE_ENTRY_EXCEPTION));
    }
}
