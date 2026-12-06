//! `SilverStripe\ORM\Connect\DatabaseException`, `DuplicateEntryException`, `GeneratedColumnValueException`
//! and `NullDatabaseException`, raised like `MySQLiConnector::throwRelevantError()`.
//!
//! The DataStore query methods return errors as strings: `"<exception class>: <message>"`
//! ([`DatabaseException::to_error_string`]); [`DatabaseException::parse`] reads one back.

use std::sync::LazyLock;

use regex::Regex;

use crate::php_serialize::PhpValue;
use crate::view::parsers::sql_formatter::SQLFormatter;

/// DatabaseException::class
pub const DATABASE_EXCEPTION: &str = "SilverStripe\\ORM\\Connect\\DatabaseException";
/// DuplicateEntryException::class (a duplicate entry for a unique key)
pub const DUPLICATE_ENTRY_EXCEPTION: &str = "SilverStripe\\ORM\\Connect\\DuplicateEntryException";
/// GeneratedColumnValueException::class (a value written to a generated column)
pub const GENERATED_COLUMN_VALUE_EXCEPTION: &str = "SilverStripe\\ORM\\Connect\\GeneratedColumnValueException";
/// NullDatabaseException extends LogicException: NullDatabase can't run queries
pub const NULL_DATABASE_EXCEPTION: &str = "SilverStripe\\ORM\\Connect\\NullDatabaseException";

static DUPLICATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Duplicate entry '(?P<val>[^']*)' for key '?(?P<key>[^']+)'?").unwrap());
static GENERATED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"The value specified for generated column '(?P<col>[^']+)' in table '(?P<table>[^']+)' is not allowed").unwrap());

/// A database exception as a value: its class, message and (for a failed query) the SQL and parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct DatabaseException {
    /// DatabaseException, DuplicateEntryException or GeneratedColumnValueException
    pub class: &'static str,
    /// getMessage()
    pub message: String,
    /// getSQL()
    pub sql: Option<String>,
    /// getParameters()
    pub parameters: Vec<PhpValue>,
    /// DuplicateEntryException::getKeyName()
    pub key_name: Option<String>,
    /// DuplicateEntryException::getDuplicatedValue()
    pub duplicated_value: Option<String>,
    /// GeneratedColumnValueException::getColumn()
    pub column: Option<String>,
    /// GeneratedColumnValueException::getTable()
    pub table: Option<String>,
}

impl DatabaseException {
    /// MySQLiConnector::throwRelevantError(): 1062 / 1586 are a duplicate entry, 3105 a value for a generated
    /// column, anything else DBConnector::databaseError()
    pub fn from_mysql(message: &str, code: u16, sql: Option<&str>, parameters: &[PhpValue]) -> Self {
        let mut e = DatabaseException {
            class: DATABASE_EXCEPTION,
            message: Self::query_message(message, sql),
            sql: sql.map(String::from),
            parameters: parameters.to_vec(),
            key_name: None,
            duplicated_value: None,
            column: None,
            table: None,
        };
        match code {
            1062 | 1586 => {
                e.class = DUPLICATE_ENTRY_EXCEPTION;
                if let Some(c) = DUPLICATE.captures(message) {
                    // MySQL includes the table name in the key, but MariaDB doesn't
                    e.key_name = Some(c["key"].rsplit('.').next().unwrap_or("").to_string());
                    e.duplicated_value = Some(c["val"].to_string());
                }
            }
            3105 => {
                e.class = GENERATED_COLUMN_VALUE_EXCEPTION;
                if let Some(c) = GENERATED.captures(message) {
                    e.column = Some(c["col"].to_string());
                    e.table = Some(c["table"].to_string());
                }
            }
            _ => {}
        }
        e
    }

    /// a mysql crate error: its server error code and message, or the client error as a DatabaseException
    pub fn from_mysql_error(err: &mysql::Error, sql: Option<&str>, parameters: &[PhpValue]) -> Self {
        match err {
            mysql::Error::MySqlError(m) => Self::from_mysql(&m.message, m.code, sql, parameters),
            e => Self::from_mysql(&e.to_string(), 0, sql, parameters),
        }
    }

    /// DBConnector::databaseError(): "Couldn't run query:\n\n<SQLFormatter::formatPlain($sql)>\n\n<message>"
    fn query_message(message: &str, sql: Option<&str>) -> String {
        match sql {
            Some(sql) if !sql.is_empty() => format!("Couldn't run query:\n\n{}\n\n{message}", SQLFormatter.format_plain(sql)),
            _ => message.to_string(),
        }
    }

    /// The error string the DataStore returns: `"<exception class>: <message>"` (read back by `parse()`).
    pub fn to_error_string(&self) -> String {
        format!("{}: {}", self.class, self.message)
    }

    /// the class and message of an error string from the DataStore; key/value and column/table are read
    /// from the message again
    pub fn parse(e: &str) -> Option<DatabaseException> {
        let class = [DATABASE_EXCEPTION, DUPLICATE_ENTRY_EXCEPTION, GENERATED_COLUMN_VALUE_EXCEPTION]
            .into_iter()
            .find(|c| e.starts_with(c) && e[c.len()..].starts_with(": "))?;
        let message = e[class.len() + 2..].to_string();
        let mut out = DatabaseException { class, message, sql: None, parameters: vec![], key_name: None, duplicated_value: None, column: None, table: None };
        if class == DUPLICATE_ENTRY_EXCEPTION {
            if let Some(c) = DUPLICATE.captures(&out.message) {
                out.key_name = Some(c["key"].rsplit('.').next().unwrap_or("").to_string());
                out.duplicated_value = Some(c["val"].to_string());
            }
        } else if class == GENERATED_COLUMN_VALUE_EXCEPTION {
            if let Some(c) = GENERATED.captures(&out.message) {
                out.column = Some(c["col"].to_string());
                out.table = Some(c["table"].to_string());
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_entry() {
        let e = DatabaseException::from_mysql("Duplicate entry '1-5-Page' for key 'ChangeSetItem.ObjectUniquePerChangeSet'", 1062, Some("INSERT INTO \"X\" VALUES (?)"), &[]);
        assert_eq!(e.class, DUPLICATE_ENTRY_EXCEPTION);
        assert_eq!(e.key_name.as_deref(), Some("ObjectUniquePerChangeSet"));
        assert_eq!(e.duplicated_value.as_deref(), Some("1-5-Page"));
        assert!(e.message.starts_with("Couldn't run query:\n\n"));
        assert_eq!(DatabaseException::parse(&e.to_error_string()).unwrap().key_name, e.key_name);
    }

    #[test]
    fn generated_column() {
        let e = DatabaseException::from_mysql("The value specified for generated column 'G' in table 'T' is not allowed.", 3105, None, &[]);
        assert_eq!((e.class, e.column.as_deref(), e.table.as_deref()), (GENERATED_COLUMN_VALUE_EXCEPTION, Some("G"), Some("T")));
        assert_eq!(e.message, "The value specified for generated column 'G' in table 'T' is not allowed.");
    }
}
