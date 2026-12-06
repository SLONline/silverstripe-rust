//! `SilverStripe\ORM\Connect\MySQLDatabase` – the MySQL database: its connection parameters
//! (charset, collation, sql_mode, timezone), the MySQL clauses, named locks, transactions through a
//! NestedTransactionManager over a MySQLTransactionManager (which runs its statements through this
//! database's query()), and searchEngine(), the fulltext search of SiteTree and File records
//! (FulltextSearchable's `SearchFields` indexes) the CMS's SearchForm uses.
//!
//! The database is shared (`Rc`): its transaction manager reaches it back through a weak reference.
//! [`search_engine`] runs on the request's DataStore connection.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::LazyLock;

use regex::Regex;

use super::database::{Database, DatabaseBase, SortValue};
use super::db_connector::{DBConnector, DbResult};
use super::db_schema_manager::{DBSchemaManager, Rows};
use super::my_sql_schema_manager::{MySQLSchemaManager, SchemaConn};
use super::my_sql_transaction_manager::{MySQLTransactionManager, QueryRunner};
use super::my_sqli_connector::MySQLiConnector;
use super::nested_transaction_manager::NestedTransactionManager;
use super::transaction_manager::TransactionManager;
use crate::core::config::config::Config;
use crate::dev::debug_view::E_USER_ERROR;
use crate::core::convert::htmlentities_noquotes;
use crate::orm::connect::my_sql_schema_manager::{escape, CHARSET};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;


/// MySQLDatabase::class
pub const MY_SQL_DATABASE: &str = "SilverStripe\\ORM\\Connect\\MySQLDatabase";

static MARIADB_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)((\d+\.){2}\d+)-mariadb").unwrap());
static PROPER_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.){2}\d+$").unwrap());
static FORMAT_CHAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)%(.)").unwrap());
static NOW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^now$").unwrap());
static DATETIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$").unwrap());
static INTERVAL_PLURAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(year|month|day|hour|minute|second)s").unwrap());

/// version_compare() of two numeric dotted versions: -1, 0 or 1
pub fn version_compare(a: &str, b: &str) -> i32 {
    let pa: Vec<i64> = a.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let pb: Vec<i64> = b.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    for i in 0..pa.len().max(pb.len()) {
        // a missing part is lower than a present one
        match (pa.get(i), pb.get(i)) {
            (Some(x), Some(y)) if x != y => return if x < y { -1 } else { 1 },
            (Some(_), None) => return 1,
            (None, Some(_)) => return -1,
            _ => {}
        }
    }
    0
}

/// `now` → NOW(), a `Y-m-d H:i:s` datetime quoted, anything else as it is
fn date_operand(date: &str) -> String {
    if NOW.is_match(date) {
        "NOW()".into()
    } else if DATETIME.is_match(date) {
        format!("'{date}'")
    } else {
        date.into()
    }
}

/// the queries of the transaction manager: `$this->dbConn->query($sql)` on the database
struct DatabaseRunner(Weak<MySQLDatabase>);

impl QueryRunner for DatabaseRunner {
    fn query(&self, sql: &str) -> Result<(), String> {
        let db = self.0.upgrade().ok_or_else(|| "Error: Call to a member function query() on null".to_string())?;
        Database::query(&*db, sql, E_USER_ERROR)?;
        Ok(())
    }
}

/// `SilverStripe\ORM\Connect\MySQLDatabase`: the MySQL database, with nested transactions (savepoints).
pub struct MySQLDatabase {
    base: DatabaseBase,
    me: Weak<MySQLDatabase>,
    /// private $transactionManager
    transaction_manager: RefCell<Option<NestedTransactionManager<'static>>>,
    /// private int $transactionNesting
    transaction_nesting: Cell<i64>,
}

impl MySQLDatabase {
    /// the database as the Injector makes it: a MySQLiConnector and a MySQLQueryBuilder
    pub fn create() -> Rc<MySQLDatabase> {
        Self::with_connector(Rc::new(RefCell::new(MySQLiConnector::new())))
    }

    /// the database over a connector
    pub fn with_connector(connector: Rc<RefCell<dyn DBConnector>>) -> Rc<MySQLDatabase> {
        Rc::new_cyclic(|me| MySQLDatabase {
            base: DatabaseBase {
                connector: Some(connector),
                query_builder: Some("SilverStripe\\ORM\\Connect\\MySQLQueryBuilder"),
                query_count: Cell::new(0),
            },
            me: me.clone(),
            transaction_manager: RefCell::new(None),
            transaction_nesting: Cell::new(0),
        })
    }

    /// setSQLMode($mode)
    pub fn set_sql_mode(&self, mode: &str) -> DbResult<()> {
        if mode.is_empty() || mode == "0" {
            return Ok(());
        }
        self.prepared_query("SET sql_mode = ?", &[PhpValue::Str(mode.into())], E_USER_ERROR)?;
        Ok(())
    }

    /// selectTimezone($timezone)
    pub fn select_timezone(&self, timezone: &str) -> DbResult<()> {
        if timezone.is_empty() || timezone == "0" {
            return Ok(());
        }
        self.prepared_query("SET SESSION time_zone = ?", &[PhpValue::Str(timezone.into())], E_USER_ERROR)?;
        Ok(())
    }

    /// getMariaDBVersion($version): the x.y.z of a `x.y.z-mariadb` version
    fn get_maria_db_version(version: &str) -> Option<String> {
        MARIADB_VERSION.captures(version).map(|m| m[1].to_string())
    }

    /// compareVersion($actualVersion, $atLeastVersion): lower when not a proper version number
    fn compare_version(actual_version: &str, at_least_version: &str) -> i32 {
        if !PROPER_VERSION.is_match(actual_version) {
            return -1;
        }
        version_compare(actual_version, at_least_version)
    }

    /// getTransactionManager(), for the callback
    fn with_transaction_manager<R>(&self, f: impl FnOnce(&mut NestedTransactionManager<'static>) -> R) -> R {
        let mut tm = self.transaction_manager.borrow_mut();
        let tm = tm.get_or_insert_with(|| {
            let runner: Rc<dyn QueryRunner> = Rc::new(DatabaseRunner(self.me.clone()));
            NestedTransactionManager::new(Box::new(MySQLTransactionManager::new(runner)))
        });
        f(tm)
    }

    /// resetTransactionNesting(): MySQLiConnector is no TransactionalDBConnector
    fn reset_transaction_nesting(&self) {
        self.transaction_nesting.set(0);
    }

    /// getLockIdentifier($name): prefixed with the database name
    fn get_lock_identifier(&self, name: &str) -> DbResult<String> {
        let db_name = self.connector("getSelectedDatabase")?.borrow().get_selected_database().unwrap_or_default();
        self.escape_string(&format!("{db_name}_{name}"))
    }

    /// `(bool) $this->query($sql)->value()`
    fn bool_value(&self, sql: &str) -> DbResult<bool> {
        let value = match Database::query(self, sql, E_USER_ERROR)? {
            Some(mut q) => q.value()?,
            None => return Err("Error: Call to a member function value() on null".into()),
        };
        Ok(value.is_some_and(|v| !v.is_empty()))
    }

    /// getSchemaManager() over this database
    pub fn schema_manager(&self) -> MySQLSchemaManager<'_> {
        MySQLSchemaManager::new(self)
    }
}

impl SchemaConn for MySQLDatabase {
    fn query(&self, sql: &str) -> Result<(Rows, u64), String> {
        let rows = match Database::query(self, sql, E_USER_ERROR)? {
            Some(mut q) => q.get_iterator()?,
            None => vec![],
        };
        let affected = self.affected_rows()?.max(0) as u64;
        Ok((rows, affected))
    }

    fn prepared_exec(&self, sql: &str, params: &[PhpValue]) -> Result<(u64, u64), String> {
        self.prepared_query(sql, params, E_USER_ERROR)?;
        let affected = self.affected_rows()?.max(0) as u64;
        let id = self.get_generated_id("")?.max(0) as u64;
        Ok((affected, id))
    }
}

impl Database for MySQLDatabase {
    fn base(&self) -> &DatabaseBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut DatabaseBase {
        &mut self.base
    }

    fn class(&self) -> &'static str {
        MY_SQL_DATABASE
    }

    fn with_schema_manager(&self, f: &mut dyn FnMut(&mut dyn DBSchemaManager)) {
        let mut sm = self.schema_manager();
        f(&mut sm);
    }

    /// connect($parameters): the connection charset and collation, sql_mode, the timezone, the
    /// database
    fn connect(&self, parameters: &[(String, PhpValue)]) -> DbResult<()> {
        let config = Config::for_class(MY_SQL_DATABASE);
        let mut parameters = parameters.to_vec();
        let empty = |ps: &[(String, PhpValue)], k: &str| ps.iter().find(|(n, _)| n == k).is_none_or(|(_, v)| v.is_empty());
        for (key, setting) in [("charset", "connection_charset"), ("collation", "connection_collation")] {
            if empty(&parameters, key) {
                if let Some(value) = config.get_string(setting).filter(|v| !v.is_empty() && v != "0") {
                    match parameters.iter_mut().find(|(n, _)| n == key) {
                        Some(slot) => slot.1 = PhpValue::Str(value),
                        None => parameters.push((key.into(), PhpValue::Str(value))),
                    }
                }
            }
        }
        self.connector("connect")?.borrow_mut().connect(&parameters, false)?;
        self.set_sql_mode(&config.get_string("sql_mode").unwrap_or_default())?;
        if let Some((_, timezone)) = parameters.iter().find(|(n, v)| n == "timezone" && !v.is_null()) {
            self.select_timezone(&timezone.to_php_string())?;
        }
        if let Some((_, database)) = parameters.iter().find(|(n, v)| n == "database" && !v.is_empty()) {
            self.select_database(&database.to_php_string(), false, None)?;
        }
        Ok(())
    }

    fn table_list(&self) -> DbResult<Vec<String>> {
        Ok(self.schema_manager().table_list().into_iter().map(|(_, t)| t).collect())
    }

    fn database_exists(&self, name: &str) -> DbResult<bool> {
        Ok(self.schema_manager().database_exists(name))
    }

    fn database_list(&self) -> DbResult<Vec<String>> {
        Ok(self.schema_manager().database_list())
    }

    fn create_database(&self, name: &str) -> DbResult<()> {
        self.schema_manager().create_database(name);
        Ok(())
    }

    fn drop_database(&self, name: &str) -> DbResult<()> {
        self.schema_manager().drop_database(name);
        Ok(())
    }

    fn supports_collations(&self) -> bool {
        true
    }

    fn supports_timezone_override(&self) -> bool {
        true
    }

    fn get_database_server(&self) -> String {
        "mysql".into()
    }

    /// supportsCteQueries($recursive = false): MariaDB from 10.2.1 (recursive 10.2.2), MySQL from
    /// 8.0.1
    fn supports_cte_queries(&self, recursive: bool) -> DbResult<bool> {
        let version = self.get_version()?;
        if let Some(maria_db_version) = Self::get_maria_db_version(&version) {
            let supported_from = if recursive { "10.2.2" } else { "10.2.1" };
            return Ok(Self::compare_version(&maria_db_version, supported_from) >= 0);
        }
        Ok(Self::compare_version(&version, "8.0.1") >= 0)
    }

    fn supports_transactions(&self) -> bool {
        true
    }

    fn supports_savepoints(&self) -> bool {
        self.with_transaction_manager(|tm| tm.supports_savepoints())
    }

    fn transaction_start(&self, transaction_mode: Option<&str>, session_characteristics: Option<&str>) -> DbResult<()> {
        self.with_transaction_manager(|tm| tm.transaction_start(transaction_mode, session_characteristics))?;
        Ok(())
    }

    fn transaction_savepoint(&self, savepoint: &str) -> DbResult<()> {
        self.with_transaction_manager(|tm| tm.transaction_savepoint(savepoint))?;
        Ok(())
    }

    fn transaction_rollback(&self, savepoint: Option<&str>) -> DbResult<Option<bool>> {
        self.with_transaction_manager(|tm| tm.transaction_rollback(savepoint))
    }

    fn transaction_depth(&self) -> i64 {
        self.with_transaction_manager(|tm| tm.transaction_depth())
    }

    fn transaction_end(&self) -> DbResult<Option<bool>> {
        self.with_transaction_manager(|tm| tm.transaction_end(false))
    }

    /// inspectQuery($sql): any DDL discards transactions
    fn inspect_query(&self, sql: &str) -> DbResult<()> {
        let is_ddl = self.connector("isQueryDDL")?.borrow().is_query_ddl(sql);
        if is_ddl {
            self.reset_transaction_nesting();
        }
        Ok(())
    }

    fn null_safe_equals_clause(&self, field1: &str, field2: &str) -> String {
        format!("{field1} <=> {field2}")
    }

    fn comparison_clause(&self, field: &str, value: &str, exact: bool, negate: bool, case_sensitive: Option<bool>, parameterised: bool) -> String {
        let comp = if exact && case_sensitive.is_none() {
            if negate { "!=".to_string() } else { "=".to_string() }
        } else {
            let comp = if case_sensitive == Some(true) { "LIKE BINARY" } else { "LIKE" };
            if negate { format!("NOT {comp}") } else { comp.to_string() }
        };
        if parameterised {
            format!("{field} {comp} ?")
        } else {
            format!("{field} {comp} '{value}'")
        }
    }

    fn formatted_datetime_clause(&self, date: &str, format: &str) -> String {
        for m in FORMAT_CHAR.captures_iter(format) {
            if !["Y", "m", "d", "H", "i", "s", "U"].contains(&&m[1]) {
                // user_error(..., E_USER_WARNING)
                eprintln!("formattedDatetimeClause(): unsupported format character %{}", &m[1]);
            }
        }
        let date = date_operand(date);
        if format == "%U" {
            return format!("UNIX_TIMESTAMP({date})");
        }
        format!("DATE_FORMAT({date}, '{format}')")
    }

    fn datetime_interval_clause(&self, date: &str, interval: &str) -> String {
        let interval = INTERVAL_PLURAL.replace_all(interval, "$1");
        format!("{} + INTERVAL {interval}", date_operand(date))
    }

    fn datetime_difference_clause(&self, date1: &str, date2: &str) -> String {
        format!("UNIX_TIMESTAMP({}) - UNIX_TIMESTAMP({})", date_operand(date1), date_operand(date2))
    }

    fn supports_locks(&self) -> bool {
        true
    }

    fn can_lock(&self, name: &str) -> DbResult<bool> {
        let id = self.get_lock_identifier(name)?;
        self.bool_value(&format!("SELECT IS_FREE_LOCK('{id}')"))
    }

    fn get_lock(&self, name: &str, timeout: i64) -> DbResult<bool> {
        let id = self.get_lock_identifier(name)?;
        self.bool_value(&format!("SELECT GET_LOCK('{id}', {timeout})"))
    }

    fn release_lock(&self, name: &str) -> DbResult<bool> {
        let id = self.get_lock_identifier(name)?;
        self.bool_value(&format!("SELECT RELEASE_LOCK('{id}')"))
    }

    fn now(&self) -> String {
        "NOW()".into()
    }

    fn random(&self) -> String {
        "RAND()".into()
    }

    /// clearTable($table): DELETE (quicker than TRUNCATE), then the auto increment back to 1
    fn clear_table(&self, table: &str) -> DbResult<()> {
        Database::query(self, &format!("DELETE FROM \"{table}\""), E_USER_ERROR)?;
        Database::query(self, &format!("ANALYZE TABLE \"{table}\""), E_USER_ERROR)?;
        let selected = self.get_selected_database()?.map(PhpValue::Str).unwrap_or(PhpValue::Null);
        let auto_increment = match self.prepared_query(
            "SELECT \"AUTO_INCREMENT\" FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
            &[selected, PhpValue::Str(table.into())],
            E_USER_ERROR,
        )? {
            Some(mut q) => q.value()?,
            None => return Err("Error: Call to a member function value() on null".into()),
        };
        if auto_increment.is_some_and(|v| super::query::to_float(&v) > 1.0) {
            Database::query(self, &format!("ALTER TABLE \"{table}\" AUTO_INCREMENT = 1"), E_USER_ERROR)?;
        }
        Ok(())
    }

    fn sort_by_field(&self, field: &str, values: &[SortValue]) -> String {
        let sql_ids: Vec<String> = values.iter().map(|v| v.escaped()).collect();
        format!("FIELD({field}, {})", sql_ids.join(","))
    }
}

const PAGE_CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTree";
const FILE_CLASS: &str = "SilverStripe\\Assets\\File";

/// The PaginatedList searchEngine() returns: the records of the page (already limited), its start, length
/// and the total of all pages
#[derive(Default)]
pub struct SearchResults {
    /// The records of the page.
    pub items: Vec<DataObject>,
    /// The offset of the page.
    pub page_start: i64,
    /// The page length.
    pub page_length: i64,
    /// The number of matches over all pages.
    pub total_items: i64,
}

/// The optional arguments of searchEngine()
pub struct SearchOptions<'a> {
    /// `$sortBy`: the ORDER BY clause (default `Relevance DESC`).
    pub sort_by: &'a str,
    /// `$extraFilter`: an extra WHERE condition (for the pages, and for the files unless `alternative_file_filter` is given).
    pub extra_filter: &'a str,
    /// `$booleanSearch`: MATCH … IN BOOLEAN MODE.
    pub boolean_search: bool,
    /// `$alternativeFileFilter`: the files' condition in place of `extra_filter` (only used when that is set).
    pub alternative_file_filter: &'a str,
    /// `$invertedMatch`: negate the match condition.
    pub inverted_match: bool,
}

impl Default for SearchOptions<'_> {
    fn default() -> Self {
        SearchOptions { sort_by: "Relevance DESC", extra_filter: "", boolean_search: false, alternative_file_filter: "", inverted_match: false }
    }
}

/// MySQLDatabase::searchEngine($classesToSearch, $keywords, $start, $pageLength, ...)
pub fn search_engine(ds: &DataStore, classes_to_search: &[String], keywords: &str, start: i64, page_length: i64, o: &SearchOptions) -> Result<SearchResults, OrmError> {
    if DataObjectSchema::spec(PAGE_CLASS).is_none() {
        return Err(OrmError { class: "Exception", message: "MySQLDatabase->searchEngine() requires \"SiteTree\" class".into(), result: None });
    }
    if DataObjectSchema::spec(FILE_CLASS).is_none() {
        return Err(OrmError { class: "Exception", message: "MySQLDatabase->searchEngine() requires \"File\" class".into(), result: None });
    }
    let keywords = escape(keywords);
    let html_entity_keywords = htmlentities_noquotes(&keywords);
    let boolean = if o.boolean_search { "IN BOOLEAN MODE" } else { "" };

    let mut page_filter = String::new();
    let mut file_filter = String::new();
    if !o.extra_filter.is_empty() {
        page_filter = format!(" AND {}", o.extra_filter);
        file_filter = if o.alternative_file_filter.is_empty() { page_filter.clone() } else { format!(" AND {}", o.alternative_file_filter) };
    }
    // Always ensure that only pages/files with ShowInSearch = 1 can be searched
    page_filter.push_str(" AND ShowInSearch <> 0");
    file_filter.push_str(" AND ShowInSearch <> 0");

    let not_match = if o.inverted_match { "NOT " } else { "" };
    let (page_match, file_match, page_relevance, file_relevance) = if !keywords.is_empty() {
        let page_match = format!(
            "\n\t\t\t\tMATCH (Title, MenuTitle, Content, MetaDescription) AGAINST ('{keywords}' {boolean})\n\t\t\t\t+ MATCH (Title, MenuTitle, Content, MetaDescription) AGAINST ('{html_entity_keywords}' {boolean})\n\t\t\t"
        );
        let file_match = format!("MATCH (Name, Title) AGAINST ('{keywords}' {boolean}) AND ClassName = '{}'", escape(FILE_CLASS));
        // the relevance search: a boolean mode search converted into a normal one
        let strip = |s: &str| s.chars().filter(|c| !"*+@-()<>".contains(*c)).collect::<String>();
        let (rk, hk) = (strip(&keywords), strip(&html_entity_keywords));
        (
            page_match,
            file_match,
            format!("MATCH (Title, MenuTitle, Content, MetaDescription) AGAINST ('{rk}') + MATCH (Title, MenuTitle, Content, MetaDescription) AGAINST ('{hk}')"),
            format!("MATCH (Name, Title) AGAINST ('{rk}')"),
        )
    } else {
        ("1 = 1".to_string(), "1 = 1".to_string(), "1".to_string(), "1".to_string())
    };

    let empty = format!("_{CHARSET}\'\'");
    let mut sqls = vec![];
    let mut params: Vec<PhpValue> = vec![];
    let mut total = 0i64;
    for class in classes_to_search {
        let is_page = class == PAGE_CLASS;
        let (m, filter) = if is_page { (&page_match, &page_filter) } else { (&file_match, &file_filter) };
        let list = DataList::create(class).where_(&format!("{not_match}{m}{filter}"), vec![]);
        let mut query = list.get_finalised_query(None, ds.get_stage())?;
        let table = DataObjectSchema::table_name(class);
        // There's no need to do all that joining
        query.set_from(&format!("\"{table}\""));
        let col = |c: &str| (None, c.to_string());
        let named = |alias: &str, field: &String| (Some(alias.to_string()), field.clone());
        let id = (None, format!("\"{table}\".\"ID\""));
        query.set_select_aliased(if is_page {
            vec![
                col("ClassName"),
                id,
                col("ParentID"),
                col("Title"),
                col("MenuTitle"),
                col("URLSegment"),
                col("Content"),
                col("LastEdited"),
                col("Created"),
                named("Name", &empty),
                named("Relevance", &page_relevance),
                col("CanViewType"),
            ]
        } else {
            vec![
                col("ClassName"),
                id,
                col("ParentID"),
                col("Title"),
                named("MenuTitle", &empty),
                named("URLSegment", &empty),
                named("Content", &empty),
                col("LastEdited"),
                col("Created"),
                col("Name"),
                named("Relevance", &file_relevance),
                named("CanViewType", &"NULL".to_string()),
            ]
        });
        query.set_order_by_pairs(vec![]);
        let (sql, p) = query.sql();
        sqls.push(sql);
        params.extend(p);
        total += query.unlimited_row_count(ds, None).map_err(OrmError::db)?;
    }
    let full = format!("{} ORDER BY {} LIMIT {}, {}", sqls.join(" UNION "), o.sort_by, start, page_length);
    let rows = ds.prepared(&full, &params).map_err(OrmError::db)?;
    let items = rows
        .into_iter()
        .map(|r| {
            let class = r.iter().find(|(k, _)| k == "ClassName").map(|(_, v)| v.to_php_string()).unwrap_or_default();
            DataObject::hydrated(&class, r)
        })
        .collect();
    Ok(SearchResults { items, page_start: start, page_length, total_items: total })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::connect::query::{Query, Record};

    struct Rows(Vec<Record>, usize);
    impl Query for Rows {
        fn fetch(&mut self) -> Result<Option<Record>, String> {
            self.1 += 1;
            Ok(self.0.get(self.1 - 1).cloned())
        }
        fn rewind(&mut self) {
            self.1 = 0;
        }
        fn num_records(&self) -> Option<i64> {
            Some(self.0.len() as i64)
        }
    }

    /// a connector that logs its queries and answers every one with `1`
    #[derive(Default)]
    struct Log(Rc<RefCell<Vec<String>>>);
    impl DBConnector for Log {
        fn connect(&mut self, _: &[(String, PhpValue)], _: bool) -> DbResult<()> {
            Ok(())
        }
        fn get_version(&mut self) -> String {
            "10.6.8-MariaDB-1:10.6.8+maria~focal".into()
        }
        fn escape_string(&self, v: &str) -> String {
            escape(v)
        }
        fn quote_string(&self, v: &str) -> String {
            format!("'{}'", escape(v))
        }
        fn query(&mut self, sql: &str, _: i64) -> DbResult<Option<Box<dyn Query>>> {
            self.0.borrow_mut().push(sql.into());
            Ok(Some(Box::new(Rows(vec![vec![("v".into(), PhpValue::Int(1))]], 0))))
        }
        fn prepared_query(&mut self, sql: &str, p: &[PhpValue], _: i64) -> DbResult<Option<Box<dyn Query>>> {
            self.0.borrow_mut().push(format!("{sql} {:?}", p.iter().map(|v| v.to_php_string()).collect::<Vec<_>>()));
            Ok(Some(Box::new(Rows(vec![vec![("v".into(), PhpValue::Int(5))]], 0))))
        }
        fn select_database(&mut self, _: &str) -> DbResult<bool> {
            Ok(true)
        }
        fn get_selected_database(&self) -> Option<String> {
            Some("ss_db".into())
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
            true
        }
    }

    fn db() -> (Rc<MySQLDatabase>, Rc<RefCell<Vec<String>>>) {
        let log = Log::default();
        let l = log.0.clone();
        (MySQLDatabase::with_connector(Rc::new(RefCell::new(log))), l)
    }

    #[test]
    fn versions() {
        assert_eq!(version_compare("8.0.1", "8.0.1"), 0);
        assert_eq!(version_compare("8.0.12", "8.0.1"), 1);
        assert_eq!(version_compare("5.7.40", "8.0.1"), -1);
        assert_eq!(MySQLDatabase::get_maria_db_version("5.5.5-10.6.8-mariadb-1:10.6.8+maria~focal").as_deref(), Some("10.6.8"));
        assert_eq!(MySQLDatabase::compare_version("8.0.36-log", "8.0.1"), -1);
        let (db, _) = db();
        assert!(db.supports_cte_queries(true).unwrap());
    }

    #[test]
    fn clauses() {
        let (db, _) = db();
        assert_eq!(db.comparison_clause("\"A\"", "x", true, false, None, false), "\"A\" = 'x'");
        assert_eq!(db.comparison_clause("\"A\"", "x", true, true, None, true), "\"A\" != ?");
        assert_eq!(db.comparison_clause("\"A\"", "x%", false, true, Some(true), false), "\"A\" NOT LIKE BINARY 'x%'");
        assert_eq!(db.comparison_clause("\"A\"", "x", true, false, Some(false), true), "\"A\" LIKE ?");
        assert_eq!(db.formatted_datetime_clause("now", "%U"), "UNIX_TIMESTAMP(NOW())");
        assert_eq!(db.formatted_datetime_clause("2024-01-02 03:04:05", "%Y-%m"), "DATE_FORMAT('2024-01-02 03:04:05', '%Y-%m')");
        assert_eq!(db.datetime_interval_clause("\"Created\"", "+1 Days"), "\"Created\" + INTERVAL +1 Day");
        assert_eq!(db.datetime_difference_clause("now", "2024-01-02 03:04:05"), "UNIX_TIMESTAMP(NOW()) - UNIX_TIMESTAMP('2024-01-02 03:04:05')");
        assert_eq!(db.null_safe_equals_clause("a", "b"), "a <=> b");
        assert_eq!(db.sort_by_field("ID", &[SortValue::Int(3), SortValue::Str("it's".into())]), "FIELD(ID, 3,'it\\'s')");
        assert_eq!(db.escape_identifier("A.B", "."), "\"A\".\"B\"");
        assert_eq!(db.concat_operator(), " || ");
    }

    #[test]
    fn locks_and_clear_table() {
        let (db, log) = db();
        assert!(db.get_lock("x'y", 5).unwrap());
        assert!(db.can_lock("x").unwrap());
        assert!(db.release_lock("x").unwrap());
        db.clear_table("T").unwrap();
        assert_eq!(
            *log.borrow(),
            vec![
                "SELECT GET_LOCK('ss_db_x\\'y', 5)",
                "SELECT IS_FREE_LOCK('ss_db_x')",
                "SELECT RELEASE_LOCK('ss_db_x')",
                "DELETE FROM \"T\"",
                "ANALYZE TABLE \"T\"",
                "SELECT \"AUTO_INCREMENT\" FROM INFORMATION_SCHEMA.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? [\"ss_db\", \"T\"]",
                "ALTER TABLE \"T\" AUTO_INCREMENT = 1",
            ]
        );
    }

    #[test]
    fn transactions() {
        let (db, log) = db();
        db.transaction_start(None, None).unwrap();
        db.transaction_start(None, None).unwrap();
        assert_eq!(db.transaction_depth(), 2);
        db.transaction_rollback(None).unwrap();
        db.transaction_end().unwrap();
        assert_eq!(*log.borrow(), vec!["START TRANSACTION", "SAVEPOINT nesting1", "ROLLBACK TO SAVEPOINT nesting1", "COMMIT"]);
        let mut ran = false;
        let r = db.with_transaction(&mut || Err("boom".into()), Some(&mut || ran = true), None, false);
        assert_eq!(r, Err("boom".into()));
        assert!(ran);
        assert_eq!(log.borrow()[4..], ["START TRANSACTION", "ROLLBACK"]);
    }
}
