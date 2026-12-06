//! `SilverStripe\ORM\Connect\Database` – the abstract database: queries through its connector
//! (with `?previewwrite` and `?showqueries` of a dev site), escaping, the SQL clauses every database
//! shares, transactions by callback, database selection; the abstract methods are the trait's
//! required ones (MySQLDatabase implements them). The schema manager is made on demand from the
//! database itself (`$this->schemaManager->setDatabase($this)`), so the methods that use it are
//! required too.
//!
//! [`manipulate`] runs `Database::manipulate()` on the request's DataStore connection.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::db_connector::{DBConnector, DbResult};
use super::db_schema_manager::DBSchemaManager;
use super::query::Query;
use crate::control::director::Director;
use crate::core::convert;
use crate::dev::debug_view::{E_USER_ERROR, E_USER_WARNING};
use crate::orm::db::echo;
use crate::orm::queries::sql_conditional_expression::pred;
use crate::orm::queries::sql_expression::SQLExpressionTrait;
use crate::orm::queries::sql_insert::SQLInsert;
use crate::orm::queries::sql_update::SQLUpdate;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// Database::PARTIAL_QUERY
pub const PARTIAL_QUERY: &str = "partial_query";
/// Database::FULL_QUERY
pub const FULL_QUERY: &str = "full_query";

thread_local! {
    /// protected static $whitelist_array: query => PARTIAL_QUERY | FULL_QUERY
    static WHITELIST_ARRAY: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// `$_REQUEST['previewwrite']` (isset) and `$_REQUEST['showqueries']` of the request
    static REQUEST: RefCell<(bool, Option<String>)> = const { RefCell::new((false, None)) };
}

/// the request variables previewWrite() and benchmarkQuery() read (the HTTP layer sets them)
pub fn set_request_vars(previewwrite: bool, showqueries: Option<String>) {
    REQUEST.with(|r| *r.borrow_mut() = (previewwrite, showqueries));
}

/// Database::setWhitelistQueryArray($whitelistArray)
pub fn set_whitelist_query_array(whitelist_array: Vec<(String, String)>) {
    WHITELIST_ARRAY.with(|w| *w.borrow_mut() = whitelist_array);
}

/// Database::getWhitelistQueryArray()
pub fn get_whitelist_query_array() -> Vec<(String, String)> {
    WHITELIST_ARRAY.with(|w| w.borrow().clone())
}

/// addslashes()
pub fn addslashes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\'' | '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out
}

/// a value of sortByField(): an int as it is, anything else quoted
#[derive(Clone, Debug, PartialEq)]
pub enum SortValue {
    /// An integer, used as it is.
    Int(i64),
    /// Any other value, quoted with `addslashes()`.
    Str(String),
}

impl SortValue {
    /// `is_int($value) ? $value : "'" . addslashes($value) . "'"`
    pub fn escaped(&self) -> String {
        match self {
            SortValue::Int(i) => i.to_string(),
            SortValue::Str(s) => format!("'{}'", addslashes(s)),
        }
    }
}

/// the connector of a database (shared with its transaction manager)
pub type ConnectorRc = Rc<RefCell<dyn DBConnector>>;

/// the properties of Database
#[derive(Default)]
pub struct DatabaseBase {
    /// protected $connector
    pub connector: Option<ConnectorRc>,
    /// protected $queryBuilder: the class of the builder (the builders are stateless)
    pub query_builder: Option<&'static str>,
    /// protected $queryCount
    pub query_count: Cell<i64>,
}

/// `SilverStripe\ORM\Connect\Database`: the abstract database; the PHP abstract methods are the required methods (implemented by `MySQLDatabase`, `NullDatabase` …).
pub trait Database {
    /// The shared properties of the database (`DatabaseBase`).
    fn base(&self) -> &DatabaseBase;
    /// The shared properties of the database, mutable.
    fn base_mut(&mut self) -> &mut DatabaseBase;

    /// get_class($this)
    fn class(&self) -> &'static str;

    /// getConnector()
    fn get_connector(&self) -> Option<ConnectorRc> {
        self.base().connector.clone()
    }

    /// setConnector(DBConnector $connector)
    fn set_connector(&mut self, connector: ConnectorRc) {
        self.base_mut().connector = Some(connector);
    }

    /// getQueryBuilder()
    fn get_query_builder(&self) -> Option<&'static str> {
        self.base().query_builder
    }

    /// setQueryBuilder(DBQueryBuilder $queryBuilder)
    fn set_query_builder(&mut self, query_builder: &'static str) {
        self.base_mut().query_builder = Some(query_builder);
    }

    /// the connector (an Error when none is set: a call on null)
    fn connector(&self, method: &str) -> DbResult<ConnectorRc> {
        self.base().connector.clone().ok_or_else(|| format!("Error: Call to a member function {method}() on null"))
    }

    /// the step a subclass runs before `parent::query()` / `parent::preparedQuery()`
    /// (MySQLDatabase::inspectQuery()); none here
    fn inspect_query(&self, _sql: &str) -> DbResult<()> {
        Ok(())
    }

    /// query($sql, $errorLevel = E_USER_ERROR): None for a previewed write or after an error of a
    /// lower level
    fn query(&self, sql: &str, error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        self.inspect_query(sql)?;
        if self.preview_write(sql)? {
            return Ok(None);
        }
        let connector = self.connector("query")?;
        self.benchmark_query(sql, &mut |sql| connector.borrow_mut().query(sql, error_level), &[])
    }

    /// preparedQuery($sql, $parameters, $errorLevel = E_USER_ERROR)
    fn prepared_query(&self, sql: &str, parameters: &[PhpValue], error_level: i64) -> DbResult<Option<Box<dyn Query>>> {
        self.inspect_query(sql)?;
        if self.preview_write(sql)? {
            return Ok(None);
        }
        let connector = self.connector("preparedQuery")?;
        self.benchmark_query(sql, &mut |sql| connector.borrow_mut().prepared_query(sql, parameters, error_level), parameters)
    }

    /// previewWrite($sql): with `?previewwrite` on a dev site a mutable query is shown, not run
    fn preview_write(&self, sql: &str) -> DbResult<bool> {
        let previewwrite = REQUEST.with(|r| r.borrow().0);
        if previewwrite && Director::is_dev() && self.connector("isQueryMutable")?.borrow().is_query_mutable(sql) {
            // Debug::message("Will execute: $sql")
            echo(&format!("Will execute: {sql}\n"));
            return Ok(true);
        }
        Ok(false)
    }

    /// benchmarkQuery($sql, $callback, $parameters = []): with `?showqueries` on a dev site the query
    /// and its time are shown (`inline` / `backtrace` with the parameters inlined, `whitelist` only
    /// the queries of the whitelist)
    fn benchmark_query(
        &self,
        sql: &str,
        callback: &mut dyn FnMut(&str) -> DbResult<Option<Box<dyn Query>>>,
        parameters: &[PhpValue],
    ) -> DbResult<Option<Box<dyn Query>>> {
        let showqueries = REQUEST.with(|r| r.borrow().1.clone());
        let Some(showqueries) = showqueries.filter(|_| Director::is_dev()) else {
            return callback(sql);
        };
        let mut display_sql = true;
        let count = self.base().query_count.get() + 1;
        self.base().query_count.set(count);
        let start = std::time::Instant::now();
        let result = callback(sql);
        let endtime = crate::php_ops::php_round(start.elapsed().as_secs_f64(), 4);
        let mut sql = sql.to_string();
        let mode = showqueries.to_lowercase();
        if mode == "inline" || mode == "backtrace" {
            sql = crate::orm::db::DB::inline_parameters(&sql, parameters);
        } else if mode == "whitelist" {
            display_sql = false;
            for (query, search_type) in get_whitelist_query_array() {
                let full_query = search_type == FULL_QUERY && query == sql;
                let partial_query = search_type == PARTIAL_QUERY && sql.contains(&query);
                if !full_query && !partial_query {
                    continue;
                }
                sql = crate::orm::db::DB::inline_parameters(&sql, parameters);
                self.display_query(&sql, endtime);
            }
        }
        if display_sql {
            self.display_query(&sql, endtime);
        }
        // Backtrace::backtrace() for "backtrace": the Rust stack is not PHP's
        result
    }

    /// displayQuery($query, $endtime): `Debug::message("\n$queryCount: $query\n{$endtime}s\n", false)`
    fn display_query(&self, query: &str, endtime: f64) {
        let query_count = format!("{:04}", self.base().query_count.get());
        echo(&format!("\n{query_count}: {query}\n{}s\n\n", crate::php_ops::float_to_string(endtime)));
    }

    /// getGeneratedID($table)
    fn get_generated_id(&self, table: &str) -> DbResult<i64> {
        Ok(self.connector("getGeneratedID")?.borrow().get_generated_id(table))
    }

    /// isActive()
    fn is_active(&self) -> DbResult<bool> {
        Ok(self.connector("isActive")?.borrow().is_active())
    }

    /// escapeString($value)
    fn escape_string(&self, value: &str) -> DbResult<String> {
        Ok(self.connector("escapeString")?.borrow().escape_string(value))
    }

    /// quoteString($value)
    fn quote_string(&self, value: &str) -> DbResult<String> {
        Ok(self.connector("quoteString")?.borrow().quote_string(value))
    }

    /// escapeIdentifier($value, $separator = '.'): the parts in double quotes
    fn escape_identifier(&self, value: &str, separator: &str) -> String {
        let parts: Vec<&str> = if separator.is_empty() { vec![value] } else { value.split(separator).collect() };
        format!("\"{}\"", parts.join(&format!("\"{separator}\"")))
    }

    /// escapeIdentifier() of an array of parts
    fn escape_identifier_parts(&self, parts: &[&str], separator: &str) -> String {
        format!("\"{}\"", parts.join(&format!("\"{separator}\"")))
    }

    /// escapeColumnKeys($fieldValues)
    fn escape_column_keys(&self, field_values: &[(String, PhpValue)]) -> Vec<(String, PhpValue)> {
        field_values.iter().map(|(k, v)| (self.escape_identifier(k, "."), v.clone())).collect()
    }

    /// getSchemaManager(): the schema manager over this database, for the callback
    fn with_schema_manager(&self, f: &mut dyn FnMut(&mut dyn DBSchemaManager));

    /// quiet(): the schema manager's
    fn quiet(&self) {
        crate::orm::db::DB::quiet(true);
    }

    /// clearAllData(): every table of the schema manager's tableList()
    fn clear_all_data(&self) -> DbResult<()> {
        for table in self.table_list()? {
            self.clear_table(&table)?;
        }
        Ok(())
    }

    /// the tables of `$this->getSchemaManager()->tableList()`
    fn table_list(&self) -> DbResult<Vec<String>>;

    /// clearTable($table)
    fn clear_table(&self, table: &str) -> DbResult<()> {
        self.query(&format!("TRUNCATE \"{table}\""), E_USER_ERROR)?;
        Ok(())
    }

    /// nullCheckClause($field, $isNull)
    fn null_check_clause(&self, field: &str, is_null: bool) -> String {
        if is_null {
            format!("{field} IS NULL")
        } else {
            format!("{field} IS NOT NULL")
        }
    }

    /// nullSafeEqualsClause($field1, $field2)
    fn null_safe_equals_clause(&self, field1: &str, field2: &str) -> String {
        let null_field1 = self.null_check_clause(field1, true);
        let null_field2 = self.null_check_clause(field2, true);
        format!("({field1} = {field2} OR ({null_field1} AND {null_field2}))")
    }

    /// comparisonClause($field, $value, $exact = false, $negate = false, $caseSensitive = null,
    /// $parameterised = false)
    fn comparison_clause(&self, field: &str, value: &str, exact: bool, negate: bool, case_sensitive: Option<bool>, parameterised: bool) -> String;

    /// formattedDatetimeClause($date, $format)
    fn formatted_datetime_clause(&self, date: &str, format: &str) -> String;

    /// datetimeIntervalClause($date, $interval)
    fn datetime_interval_clause(&self, date: &str, interval: &str) -> String;

    /// datetimeDifferenceClause($date1, $date2)
    fn datetime_difference_clause(&self, date1: &str, date2: &str) -> String;

    /// concatOperator()
    fn concat_operator(&self) -> String {
        " || ".into()
    }

    /// supportsCollations()
    fn supports_collations(&self) -> bool;

    /// supportsTimezoneOverride()
    fn supports_timezone_override(&self) -> bool;

    /// getVersion()
    fn get_version(&self) -> DbResult<String> {
        Ok(self.connector("getVersion")?.borrow_mut().get_version())
    }

    /// getDatabaseServer()
    fn get_database_server(&self) -> String;

    /// affectedRows()
    fn affected_rows(&self) -> DbResult<i64> {
        Ok(self.connector("affectedRows")?.borrow().affected_rows())
    }

    /// supportsCteQueries($recursive = false)
    fn supports_cte_queries(&self, _recursive: bool) -> DbResult<bool> {
        Ok(false)
    }

    /// supportsTransactions()
    fn supports_transactions(&self) -> bool;

    /// supportsSavepoints()
    fn supports_savepoints(&self) -> bool {
        false
    }

    /// supportsTransactionMode($mode)
    fn supports_transaction_mode(&self, _mode: &str) -> bool {
        self.supports_transactions()
    }

    /// withTransaction($callback, $errorCallback = null, $transactionMode = false,
    /// $errorIfTransactionsUnsupported = false): the callback in a transaction, rolled back (and
    /// the error callback called) when it fails
    fn with_transaction(
        &self,
        callback: &mut dyn FnMut() -> Result<(), String>,
        error_callback: Option<&mut dyn FnMut()>,
        transaction_mode: Option<&str>,
        error_if_transactions_unsupported: bool,
    ) -> DbResult<()> {
        let supported = self.supports_transactions();
        if !supported && error_if_transactions_unsupported {
            return Err("BadMethodCallException: Transactions not supported by this database.".into());
        }
        if supported {
            self.transaction_start(transaction_mode, None)?;
        }
        if let Err(ex) = callback() {
            if supported {
                self.transaction_rollback(None)?;
            }
            if let Some(cb) = error_callback {
                cb();
            }
            return Err(ex);
        }
        if supported {
            self.transaction_end()?;
        }
        Ok(())
    }

    /// supportsExtensions($extensions)
    fn supports_extensions(&self, _extensions: &[String]) -> bool {
        false
    }

    /// transactionStart($transactionMode = false, $sessionCharacteristics = false)
    fn transaction_start(&self, transaction_mode: Option<&str>, session_characteristics: Option<&str>) -> DbResult<()>;

    /// transactionSavepoint($savepoint)
    fn transaction_savepoint(&self, savepoint: &str) -> DbResult<()>;

    /// transactionRollback($savepoint = false)
    fn transaction_rollback(&self, savepoint: Option<&str>) -> DbResult<Option<bool>>;

    /// transactionEnd(): bool|null
    fn transaction_end(&self) -> DbResult<Option<bool>>;

    /// transactionDepth()
    fn transaction_depth(&self) -> i64 {
        if self.supports_transactions() {
            // user_error(get_class($this) . " does not support transactionDepth", E_USER_WARNING)
            eprintln!("{} does not support transactionDepth (E_USER_WARNING {E_USER_WARNING})", self.class());
        }
        0
    }

    /// supportsLocks()
    fn supports_locks(&self) -> bool {
        false
    }

    /// canLock($name)
    fn can_lock(&self, _name: &str) -> DbResult<bool> {
        Ok(false)
    }

    /// getLock($name, $timeout = 5)
    fn get_lock(&self, _name: &str, _timeout: i64) -> DbResult<bool> {
        Ok(false)
    }

    /// releaseLock($name)
    fn release_lock(&self, _name: &str) -> DbResult<bool> {
        Ok(false)
    }

    /// connect($parameters)
    fn connect(&self, parameters: &[(String, PhpValue)]) -> DbResult<()> {
        self.connector("connect")?.borrow_mut().connect(parameters, false)?;
        if let Some(database) = parameters.iter().find(|(k, _)| k == "database").map(|(_, v)| v).filter(|v| !v.is_empty()) {
            self.select_database(&database.to_php_string(), false, None)?;
        }
        Ok(())
    }

    /// databaseExists($name)
    fn database_exists(&self, name: &str) -> DbResult<bool>;

    /// databaseList()
    fn database_list(&self) -> DbResult<Vec<String>>;

    /// createDatabase() of the schema manager
    fn create_database(&self, name: &str) -> DbResult<()>;

    /// dropDatabase() of the schema manager
    fn drop_database(&self, name: &str) -> DbResult<()>;

    /// selectDatabase($name, $create = false, $errorLevel = E_USER_ERROR): `error_level` None is
    /// `false` (no error)
    fn select_database(&self, name: &str, create: bool, error_level: Option<i64>) -> DbResult<bool> {
        let can_connect = crate::core::config::config::Config::for_class(self.class()).get_bool("optimistic_connect") || self.database_exists(name)?;
        if can_connect {
            return self.connector("selectDatabase")?.borrow_mut().select_database(name);
        }
        if !create {
            if let Some(level) = error_level {
                let msg = format!("Attempted to connect to non-existing database \"{name}\"");
                if level == E_USER_ERROR {
                    return Err(format!("Error: {msg}"));
                }
                if level != 0 {
                    eprintln!("{msg}");
                }
            }
            self.connector("unloadDatabase")?.borrow_mut().unload_database();
            return Ok(false);
        }
        self.create_database(name)?;
        self.connector("selectDatabase")?.borrow_mut().select_database(name)
    }

    /// dropSelectedDatabase()
    fn drop_selected_database(&self) -> DbResult<()> {
        let database_name = self.connector("getSelectedDatabase")?.borrow().get_selected_database();
        if let Some(database_name) = database_name.filter(|d| !d.is_empty() && d != "0") {
            self.connector("unloadDatabase")?.borrow_mut().unload_database();
            self.drop_database(&database_name)?;
        }
        Ok(())
    }

    /// getSelectedDatabase()
    fn get_selected_database(&self) -> DbResult<Option<String>> {
        Ok(self.connector("getSelectedDatabase")?.borrow().get_selected_database())
    }

    /// now()
    fn now(&self) -> String;

    /// random()
    fn random(&self) -> String;

    /// sortByField($field, $values): a CASE of the positions
    fn sort_by_field(&self, field: &str, values: &[SortValue]) -> String {
        let case_statements: Vec<String> = values.iter().enumerate().map(|(index, v)| format!("WHEN \"{field}\" = {} THEN {index}", v.escaped())).collect();
        let count = case_statements.len();
        let sql_case = case_statements.join(" ");
        format!("CASE {sql_case} ELSE {count} END")
    }
}

/// `$manipulation[$table]`
#[derive(Clone, Debug, Default)]
pub struct TableManipulation {
    /// The table name (the key of `$manipulation`).
    pub table: String,
    /// insert | update
    pub command: String,
    /// `fields`: column => value (column names are not escaped).
    pub fields: Vec<(String, PhpValue)>,
    /// `id`: the record ID; the update condition when `where_` is empty, and set as `ID` on an insert.
    pub id: Option<i64>,
    /// `[$predicate => $value]` conditions of an update (`where`)
    pub where_: Vec<(String, PhpValue)>,
    /// `class`: the DataObject class the table belongs to.
    pub class: String,
}

/// `$manipulation`: the per-table writes of `Database::manipulate()`, in table order.
pub type Manipulation = Vec<TableManipulation>;

/// `$manipulation[$table]` (created on first use, keeping table order)
pub fn table_mut<'a>(m: &'a mut Manipulation, table: &str) -> &'a mut TableManipulation {
    if let Some(i) = m.iter().position(|t| t.table == table) {
        return &mut m[i];
    }
    m.push(TableManipulation { table: table.into(), ..Default::default() });
    m.last_mut().unwrap()
}

/// escapeColumnKeys($fieldValues) of MySQLDatabase (ANSI quotes)
fn escape_column_keys(field_values: &[(String, PhpValue)]) -> Vec<(String, PhpValue)> {
    field_values.iter().map(|(k, v)| (convert::symbol2sql(k, "."), v.clone())).collect()
}

/// Database::manipulate() on the DataStore connection
pub fn manipulate(ds: &DataStore, manipulation: &Manipulation) -> Result<(), String> {
    for write in manipulation {
        if write.fields.is_empty() {
            continue;
        }
        let table = &write.table;
        // Note: keys of $fieldValues are not escaped
        let mut field_values = write.fields.clone();
        match write.command.as_str() {
            "update" | "insert" => {}
            c => return Err(format!("SS_Database::manipulate() Can't recognise command '{c}'")),
        }
        if write.command == "update" {
            let mut query = SQLUpdate::create(&format!("\"{table}\""), escape_column_keys(&field_values), vec![])?;
            // Set best condition to use
            if !write.where_.is_empty() {
                query.add_where(write.where_.iter().map(|(k, v)| pred(k, v.clone())).collect())?;
            } else if let Some(id) = write.id.filter(|id| *id != 0) {
                query.add_where(vec![pred("\"ID\"", PhpValue::Int(id))])?;
            }
            // Test to see if this update query shouldn't, in fact, be an insert
            if query.select_count(ds)? != 0 {
                query.execute(ds)?;
                continue;
            }
            // ...if not, we'll skip on to the insert code
        }
        // Ensure that the ID clause is given if possible
        if !field_values.iter().any(|(k, v)| k == "ID" && !v.is_null()) {
            if let Some(id) = write.id {
                match field_values.iter_mut().find(|(k, _)| k == "ID") {
                    Some(slot) => slot.1 = PhpValue::Int(id),
                    None => field_values.push(("ID".into(), PhpValue::Int(id))),
                }
            }
        }
        let query = SQLInsert::create(Some(&format!("\"{table}\"")), escape_column_keys(&field_values))?;
        query.execute(ds)?;
    }
    Ok(())
}
