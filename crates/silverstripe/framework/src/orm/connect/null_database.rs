//! `SilverStripe\ORM\Connect\NullDatabase` – a database that can't be used: queries, the connector,
//! schema manager and query builder, writes and clearing fail with a NullDatabaseException; everything
//! else is a no-op or an empty answer (escaping returns the value as it is, SQL clauses are empty,
//! nothing is supported).

use super::database::Manipulation;
use super::database_exception::NULL_DATABASE_EXCEPTION;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\Connect\NullDatabase`: a database that fails on every query.
#[derive(Clone, Debug)]
pub struct NullDatabase {
    error_message: String,
    query_error_message: String,
}

impl Default for NullDatabase {
    fn default() -> Self {
        NullDatabase {
            error_message: "Using NullDatabase, cannot interact with database".into(),
            query_error_message: "Using NullDatabase, cannot execute query: %s".into(),
        }
    }
}

impl NullDatabase {
    /// A NullDatabase with the default error messages.
    pub fn new() -> Self {
        Self::default()
    }

    /// setErrorMessage($msg)
    pub fn set_error_message(&mut self, msg: &str) -> &mut Self {
        self.error_message = msg.to_string();
        self
    }

    /// setQueryErrorMessage($msg)
    pub fn set_query_error_message(&mut self, msg: &str) -> &mut Self {
        self.query_error_message = msg.to_string();
        self
    }

    fn error(&self) -> String {
        format!("{NULL_DATABASE_EXCEPTION}: {}", self.error_message)
    }

    /// `sprintf($this->queryErrorMessage, $sql)`
    fn query_error(&self, sql: &str) -> String {
        format!("{NULL_DATABASE_EXCEPTION}: {}", sprintf_s(&self.query_error_message, sql))
    }

    /// query($sql, $errorLevel)
    pub fn query(&self, sql: &str) -> Result<(), String> {
        Err(self.query_error(sql))
    }

    /// preparedQuery($sql, $parameters, $errorLevel)
    pub fn prepared_query(&self, sql: &str, _parameters: &[PhpValue]) -> Result<(), String> {
        Err(self.query_error(sql))
    }

    /// getConnector()
    pub fn get_connector(&self) -> Result<(), String> {
        Err(self.error())
    }

    /// getSchemaManager()
    pub fn get_schema_manager(&self) -> Result<(), String> {
        Err(self.error())
    }

    /// getQueryBuilder()
    pub fn get_query_builder(&self) -> Result<(), String> {
        Err(self.error())
    }

    /// getGeneratedID($table): no-op
    pub fn get_generated_id(&self, _table: &str) -> Option<i64> {
        None
    }

    /// isActive()
    pub fn is_active(&self) -> bool {
        true
    }

    /// escapeString($value)
    pub fn escape_string<'v>(&self, value: &'v str) -> &'v str {
        value
    }

    /// quoteString($value)
    pub fn quote_string<'v>(&self, value: &'v str) -> &'v str {
        value
    }

    /// escapeIdentifier($value, $separator)
    pub fn escape_identifier<'v>(&self, value: &'v str, _separator: &str) -> &'v str {
        value
    }

    /// escapeColumnKeys($fieldValues)
    pub fn escape_column_keys(&self, field_values: Vec<(String, PhpValue)>) -> Vec<(String, PhpValue)> {
        field_values
    }

    /// manipulate($manipulation)
    pub fn manipulate(&self, _manipulation: &Manipulation) -> Result<(), String> {
        Err(self.error())
    }

    /// clearAllData()
    pub fn clear_all_data(&self) -> Result<(), String> {
        Err(self.error())
    }

    /// clearTable($table)
    pub fn clear_table(&self, _table: &str) -> Result<(), String> {
        Err(self.error())
    }

    /// nullCheckClause($field, $isNull)
    pub fn null_check_clause(&self, _field: &str, _is_null: bool) -> String {
        String::new()
    }

    /// comparisonClause($field, $value, $exact, $negate, $caseSensitive, $parameterised)
    pub fn comparison_clause(&self, _field: &str, _value: &str, _exact: bool, _negate: bool, _case_sensitive: Option<bool>, _parameterised: bool) -> String {
        String::new()
    }

    /// formattedDatetimeClause($date, $format)
    pub fn formatted_datetime_clause(&self, _date: &str, _format: &str) -> String {
        String::new()
    }

    /// datetimeIntervalClause($date, $interval)
    pub fn datetime_interval_clause(&self, _date: &str, _interval: &str) -> String {
        String::new()
    }

    /// datetimeDifferenceClause($date1, $date2)
    pub fn datetime_difference_clause(&self, _date1: &str, _date2: &str) -> String {
        String::new()
    }

    /// concatOperator()
    pub fn concat_operator(&self) -> String {
        String::new()
    }

    /// supportsCollations()
    pub fn supports_collations(&self) -> bool {
        false
    }

    /// supportsTimezoneOverride()
    pub fn supports_timezone_override(&self) -> bool {
        false
    }

    /// getVersion()
    pub fn get_version(&self) -> String {
        String::new()
    }

    /// getDatabaseServer()
    pub fn get_database_server(&self) -> String {
        String::new()
    }

    /// affectedRows()
    pub fn affected_rows(&self) -> i64 {
        0
    }

    /// searchEngine(…): no-op
    #[allow(clippy::too_many_arguments)]
    pub fn search_engine(
        &self,
        _classes_to_search: &[String],
        _keywords: &str,
        _start: i64,
        _page_length: i64,
        _sort_by: &str,
        _extra_filter: &str,
        _boolean_search: bool,
        _alternative_file_filter: &str,
        _inverted_match: bool,
    ) -> Option<()> {
        None
    }

    /// supportsTransactions()
    pub fn supports_transactions(&self) -> bool {
        false
    }

    /// supportsSavepoints()
    pub fn supports_savepoints(&self) -> bool {
        false
    }

    /// supportsTransactionMode($mode)
    pub fn supports_transaction_mode(&self, _mode: &str) -> bool {
        false
    }

    /// withTransaction($callback, …): no-op, the callback is not called
    pub fn with_transaction<F: FnOnce()>(&self, _callback: F, _error_callback: Option<Box<dyn FnOnce()>>, _transaction_mode: Option<&str>, _error_if_transactions_unsupported: bool) -> Option<()> {
        None
    }

    /// supportsExtensions($extensions)
    pub fn supports_extensions(&self, _extensions: &[String]) -> bool {
        false
    }

    /// transactionStart($transactionMode, $sessionCharacteristics): no-op
    pub fn transaction_start(&self, _transaction_mode: Option<&str>, _session_characteristics: Option<&str>) {}

    /// transactionSavepoint($savepoint): no-op
    pub fn transaction_savepoint(&self, _savepoint: &str) {}

    /// transactionRollback($savepoint): no-op
    pub fn transaction_rollback(&self, _savepoint: Option<&str>) {}

    /// transactionEnd()
    pub fn transaction_end(&self) -> Option<bool> {
        Some(false)
    }

    /// transactionDepth()
    pub fn transaction_depth(&self) -> i64 {
        0
    }

    /// supportsLocks()
    pub fn supports_locks(&self) -> bool {
        false
    }

    /// canLock($name)
    pub fn can_lock(&self, _name: &str) -> bool {
        false
    }

    /// getLock($name, $timeout)
    pub fn get_lock(&self, _name: &str, _timeout: i64) -> bool {
        false
    }

    /// releaseLock($name)
    pub fn release_lock(&self, _name: &str) -> bool {
        false
    }

    /// connect($parameters): no-op
    pub fn connect(&self, _parameters: &[(String, PhpValue)]) {}

    /// databaseExists($name)
    pub fn database_exists(&self, _name: &str) -> bool {
        false
    }

    /// databaseList()
    pub fn database_list(&self) -> Vec<String> {
        vec![]
    }

    /// selectDatabase($name, $create, $errorLevel): no-op
    pub fn select_database(&self, _name: &str, _create: bool) -> Option<bool> {
        None
    }

    /// dropSelectedDatabase(): no-op
    pub fn drop_selected_database(&self) {}

    /// getSelectedDatabase(): no-op
    pub fn get_selected_database(&self) -> Option<String> {
        None
    }

    /// now()
    pub fn now(&self) -> String {
        String::new()
    }

    /// random()
    pub fn random(&self) -> String {
        String::new()
    }
}

/// sprintf($format, $value) with one string argument: `%s` (also `%1$s`) is the value, `%%` a percent
fn sprintf_s(format: &str, value: &str) -> String {
    let mut out = String::new();
    let mut rest = format;
    let mut used = false;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        if let Some(t) = tail.strip_prefix('%') {
            out.push('%');
            rest = t;
        } else if let Some(t) = tail.strip_prefix("1$s") {
            out.push_str(value);
            rest = t;
        } else if let Some(t) = tail.strip_prefix('s') {
            if !used {
                out.push_str(value);
                used = true;
            }
            rest = t;
        } else {
            out.push('%');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors() {
        let mut db = NullDatabase::new();
        assert_eq!(db.query("SELECT 1").unwrap_err(), "SilverStripe\\ORM\\Connect\\NullDatabaseException: Using NullDatabase, cannot execute query: SELECT 1");
        assert_eq!(db.get_schema_manager().unwrap_err(), "SilverStripe\\ORM\\Connect\\NullDatabaseException: Using NullDatabase, cannot interact with database");
        db.set_error_message("No DB").set_query_error_message("No query (%s) 100%%");
        assert_eq!(db.manipulate(&vec![]).unwrap_err(), "SilverStripe\\ORM\\Connect\\NullDatabaseException: No DB");
        assert_eq!(db.prepared_query("X", &[]).unwrap_err(), "SilverStripe\\ORM\\Connect\\NullDatabaseException: No query (X) 100%");
        assert_eq!(db.escape_string("a'b"), "a'b");
        assert_eq!(db.transaction_end(), Some(false));
        assert!(db.is_active() && !db.supports_transactions());
    }
}
