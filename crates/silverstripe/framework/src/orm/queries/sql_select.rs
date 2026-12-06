//! `SilverStripe\ORM\Queries\SQLSelect` – a SELECT: SQLConditionalExpression's FROM (tables and
//! ordered joins) and WHERE, plus the selected fields (alias => expression), DISTINCT, GROUP BY,
//! HAVING, ORDER BY (expressions selected as `_SortColumnN`), LIMIT, UNION and WITH (CTE). The SQL
//! is built by DBQueryBuilder::buildSelectQuery() with MySQLQueryBuilder's LIMIT; execute(),
//! count(), unlimitedRowCount() and lastRow() run on the request's DataStore, with the optional
//! query cache of setUseCache().

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use sha1::{Digest, Sha1};

use super::sql_conditional_expression::{FromItem, Predicates, SQLConditionalExpression, WhereCondition};
use super::sql_expression::{SQLExpression, SQLExpressionTrait};
use crate::orm::connect::db_query_builder::{DBQueryBuilder, SQLQueryRef};
use crate::orm::connect::db_schema_manager::Rows;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// SQLSelect::UNION_ALL
pub const UNION_ALL: &str = "ALL";
/// SQLSelect::UNION_DISTINCT
pub const UNION_DISTINCT: &str = "DISTINCT";

/// `/"([^"]+)"$/`: the alias of a quoted field
static QUOTED_ALIAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)"$"#).unwrap());
/// `/^(.*) (asc|desc)$/i`
static DIRECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)^(.*) (asc|desc)$").unwrap());
/// `/(\s+?)(A|DE)SC$/`
static SORT_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\s+?)(A|DE)SC$").unwrap());

thread_local! {
    /// private static array $cachedQueries: namespace => cache key => rows
    static CACHED_QUERIES: RefCell<HashMap<String, HashMap<String, Rows>>> = RefCell::new(HashMap::new());
}

/// `preg_split("/,(?![^()]*+\))/", $s)`: split on the commas outside parentheses
fn split_outside_parens(s: &str) -> Vec<String> {
    // a comma is skipped when the text after it reaches a `)` before any `(` (possessive [^()]*+)
    let mut out = vec![];
    let mut start = 0;
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b',' {
            continue;
        }
        let rest = &s[i + 1..];
        let inside = rest.find(['(', ')']).is_some_and(|p| rest.as_bytes()[p] == b')');
        if !inside {
            out.push(s[start..i].to_string());
            start = i + 1;
        }
    }
    out.push(s[start..].to_string());
    out
}

/// `$this->limit`: empty (`[]` / null), a literal string, or `['start' => …, 'limit' => …]`
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Limit {
    /// No limit.
    #[default]
    None,
    /// A literal LIMIT string.
    Literal(String),
    /// `['start' => …, 'limit' => …]`
    Array {
        /// `start`: the offset
        start: i64,
        /// `limit`: the row count; None for no row count
        limit: Option<i64>,
    },
}

impl Limit {
    /// `$this->limit` is truthy
    pub fn is_set(&self) -> bool {
        !matches!(self, Limit::None)
    }

    /// `$this->limit['start']`
    pub fn start(&self) -> i64 {
        match self {
            Limit::Array { start, .. } => *start,
            _ => 0,
        }
    }

    /// `$this->limit['limit']`
    pub fn limit(&self) -> Option<i64> {
        match self {
            Limit::Array { limit, .. } => *limit,
            _ => None,
        }
    }
}

/// one `$this->with[$name]`
#[derive(Clone, Debug)]
pub struct With {
    /// The name of the common table expression.
    pub name: String,
    /// `$cteFields`: its column names.
    pub cte_fields: Vec<String>,
    /// The query of the CTE.
    pub query: SQLSelect,
    /// WITH RECURSIVE.
    pub recursive: bool,
}

/// `SilverStripe\ORM\Queries\SQLSelect`: a SELECT query.
#[derive(Clone, Debug, Default)]
pub struct SQLSelect {
    /// FROM, WHERE, the connective and the text replacements
    pub cond: SQLConditionalExpression,
    /// protected $select: alias => field, in order
    select: Vec<(String, String)>,
    /// protected $groupby
    groupby: Vec<String>,
    /// protected $having
    having: Vec<WhereCondition>,
    /// protected array $union: (query, type)
    union: Vec<(SQLSelect, Option<String>)>,
    /// protected array $with
    with: Vec<With>,
    /// protected $distinct
    distinct: bool,
    /// protected $orderby: clause => direction
    orderby: Vec<(String, String)>,
    /// protected $limit
    limit: Limit,
    use_cache: bool,
    cache_namespace: String,
}

impl SQLSelect {
    /// SQLSelect::reset($namespace = ''): the cached queries of a namespace, or all
    pub fn reset(namespace: &str) {
        CACHED_QUERIES.with(|c| {
            let mut c = c.borrow_mut();
            if namespace.is_empty() {
                c.clear();
            } else {
                c.remove(namespace);
            }
        });
    }

    /// __construct($select = "*", $from = [], $where = [], $orderby = [], $groupby = [],
    /// $having = [], $limit = []) with the select fields and a FROM table
    pub fn create(select: &[&str], from: &str, where_: Predicates) -> Result<SQLSelect, String> {
        let mut q = SQLSelect { cache_namespace: "default".into(), ..Default::default() };
        q.cond.set_from_str(from);
        q.cond.set_where(where_)?;
        q.set_select(select);
        Ok(q)
    }

    /// the query DataQuery starts from: `(expression, alias)` fields and a base table
    pub fn new(select: Vec<(String, String)>, from_table: &str, from_alias: &str) -> SQLSelect {
        let mut q = SQLSelect { cache_namespace: "default".into(), ..Default::default() };
        if from_alias.is_empty() || from_alias == from_table {
            q.cond.set_from_str(&format!("\"{from_table}\""));
        } else {
            q.cond.set_from(vec![(Key::Str(from_alias.into()), FromItem::Table(format!("\"{from_table}\"")))]);
        }
        for (field, alias) in select {
            q.select_field(&field, Some(&alias));
        }
        q
    }

    /// setSelect($fields)
    pub fn set_select(&mut self, fields: &[&str]) -> &mut Self {
        self.select.clear();
        self.add_select_fields(fields)
    }

    /// setSelect() with `alias => field` pairs (a numeric / empty alias is derived)
    pub fn set_select_aliased(&mut self, fields: Vec<(Option<String>, String)>) -> &mut Self {
        self.select.clear();
        for (alias, field) in fields {
            if field.is_empty() {
                continue;
            }
            self.select_field(&field, alias.as_deref());
        }
        self
    }

    /// addSelect($fields)
    pub fn add_select_fields(&mut self, fields: &[&str]) -> &mut Self {
        for field in fields {
            if field.is_empty() {
                continue;
            }
            self.select_field(field, None);
        }
        self
    }

    /// addSelect($field) of one field
    pub fn add_select(&mut self, field: &str) -> &mut Self {
        self.add_select_fields(&[field])
    }

    /// selectField($field, $alias = null): the alias is the quoted name at the end, else the field
    pub fn select_field(&mut self, field: &str, alias: Option<&str>) -> &mut Self {
        let alias = match alias.filter(|a| !a.is_empty() && *a != "0") {
            Some(a) => a.to_string(),
            None => match QUOTED_ALIAS.captures(field) {
                Some(m) => m[1].to_string(),
                None => field.to_string(),
            },
        };
        match self.select.iter_mut().find(|(a, _)| *a == alias) {
            Some(slot) => slot.1 = field.to_string(),
            None => self.select.push((alias, field.to_string())),
        }
        self
    }

    /// expressionForField($field)
    pub fn expression_for_field(&self, field: &str) -> Option<String> {
        self.select.iter().find(|(a, _)| a == field).map(|(_, f)| f.clone())
    }

    /// setDistinct($value)
    pub fn set_distinct(&mut self, value: bool) -> &mut Self {
        self.distinct = value;
        self
    }

    /// getDistinct()
    pub fn get_distinct(&self) -> bool {
        self.distinct
    }

    /// getLimit()
    pub fn get_limit(&self) -> &Limit {
        &self.limit
    }

    /// setLimit($limit, $offset = 0) with a numeric limit or null
    pub fn set_limit(&mut self, limit: Option<i64>, offset: i64) -> Result<&mut Self, String> {
        if limit.is_some_and(|l| l < 0) || offset < 0 {
            return Err("InvalidArgumentException: SQLSelect::setLimit() only takes positive values".into());
        }
        self.limit = match limit {
            Some(l) => Limit::Array { start: offset, limit: Some(l) },
            None if offset != 0 => Limit::Array { start: offset, limit: None },
            None => Limit::None,
        };
        Ok(self)
    }

    /// setLimit($limit) with a string: `start,limit` or `limit OFFSET start`
    pub fn set_limit_str(&mut self, limit: &str) -> &mut Self {
        if limit.is_empty() || limit == "0" {
            self.limit = Limit::None;
            return self;
        }
        let (start, inner) = if limit.contains(',') {
            let (s, l) = limit.split_once(',').unwrap();
            (s.to_string(), l.to_string())
        } else {
            let upper = limit.to_uppercase();
            match upper.split_once(" OFFSET ") {
                Some((l, s)) => (s.to_string(), l.to_string()),
                None => (String::new(), upper),
            }
        };
        let int = |s: &str| PhpValue::Str(s.to_string()).to_int();
        self.limit = Limit::Array { start: int(&start), limit: Some(int(&inner)) };
        self
    }

    /// setLimit() with the limit of another query (aggregate())
    pub fn set_limit_value(&mut self, limit: Limit) -> &mut Self {
        self.limit = limit;
        self
    }

    /// setOrderBy($clauses = null, $direction = null)
    pub fn set_order_by(&mut self, clauses: &str, direction: Option<&str>) -> &mut Self {
        self.orderby.clear();
        self.add_order_by(clauses, direction)
    }

    /// setOrderBy() with `clause => direction` pairs (a None clause key: the direction parsed from the value)
    pub fn set_order_by_pairs(&mut self, clauses: Vec<(Option<String>, String)>) -> &mut Self {
        self.orderby.clear();
        self.add_order_by_pairs(clauses)
    }

    /// addOrderBy($clauses, $direction) with a string: comma separated (outside parentheses)
    pub fn add_order_by(&mut self, clauses: &str, direction: Option<&str>) -> &mut Self {
        if clauses.is_empty() || clauses == "0" {
            return self;
        }
        let sort = if clauses.contains('(') { split_outside_parens(clauses) } else { clauses.split(',').map(String::from).collect() };
        // `list($column, $direction) = …`: each clause's direction is the default of the next one
        let mut pairs = vec![];
        let mut direction = direction.map(String::from);
        for clause in sort {
            let (column, dir) = Self::get_direction_from_string(&clause, direction.as_deref());
            direction = Some(dir.clone());
            pairs.push((Some(column), dir));
        }
        self.add_order_by_pairs(pairs)
    }

    /// addOrderBy() with an array: `column => direction`, or (no key) `"column dir"` values
    pub fn add_order_by_pairs(&mut self, clauses: Vec<(Option<String>, String)>) -> &mut Self {
        if clauses.is_empty() {
            return self;
        }
        for (key, value) in clauses {
            let (column, column_dir) = match key {
                Some(k) => (k.trim().to_string(), value.trim().to_uppercase()),
                None => Self::get_direction_from_string(&value, None),
            };
            match self.orderby.iter_mut().find(|(c, _)| *c == column) {
                Some(slot) => slot.1 = column_dir,
                None => self.orderby.push((column, column_dir)),
            }
        }
        // If sort contains a public function call, let's move the sort clause into a separate selected field.
        if !self.orderby.is_empty() {
            let mut i = 0;
            let mut orderby = vec![];
            for (clause, dir) in std::mem::take(&mut self.orderby).iter().map(|(c, d)| (c.clone(), d.clone())).collect::<Vec<_>>() {
                let mut clause = clause;
                if clause.contains('(') || clause.contains(' ') {
                    clause = clause.trim().to_string();
                    let mut column;
                    loop {
                        column = format!("_SortColumn{i}");
                        i += 1;
                        let quoted = format!("\"{column}\"");
                        if !orderby.iter().any(|(c, _): &(String, String)| *c == quoted) {
                            break;
                        }
                    }
                    self.select_field(&clause, Some(&column));
                    clause = format!("\"{column}\"");
                }
                match orderby.iter_mut().find(|(c, _): &&mut (String, String)| *c == clause) {
                    Some(slot) => slot.1 = dir,
                    None => orderby.push((clause, dir)),
                }
            }
            self.orderby = orderby;
        }
        self
    }

    /// getDirectionFromString($value, $defaultDirection = null)
    fn get_direction_from_string(value: &str, default_direction: Option<&str>) -> (String, String) {
        match DIRECTION.captures(value) {
            Some(m) => (m[1].trim().to_string(), m[2].to_uppercase()),
            None => (value.to_string(), default_direction.filter(|d| !d.is_empty()).unwrap_or("ASC").to_string()),
        }
    }

    /// getOrderBy(): clause => direction (a clause with a space is split into clause and direction)
    pub fn get_order_by(&self) -> Vec<(String, String)> {
        let mut orderby = self.orderby.clone();
        let mut i = 0;
        while i < orderby.len() {
            let v = orderby[i].1.clone();
            if v.contains(' ') {
                orderby.remove(i);
                let rule: Vec<&str> = v.trim().split(' ').collect();
                let clause = rule[0].to_string();
                let dir = rule.get(1).map(|d| d.to_string()).unwrap_or_else(|| "ASC".into());
                match orderby.iter_mut().find(|(c, _)| *c == clause) {
                    Some(slot) => slot.1 = dir,
                    None => orderby.push((clause, dir)),
                }
                continue;
            }
            i += 1;
        }
        orderby
    }

    /// reverseOrderBy()
    pub fn reverse_order_by(&mut self) -> &mut Self {
        let order = self.get_order_by();
        self.orderby.clear();
        for (clause, dir) in order {
            let dir = if dir.to_uppercase() == "DESC" { "ASC" } else { "DESC" };
            self.add_order_by(&clause, Some(dir));
        }
        self
    }

    /// setGroupBy($groupby)
    pub fn set_group_by(&mut self, groupby: Vec<String>) -> &mut Self {
        self.groupby.clear();
        self.add_group_by_list(groupby)
    }

    /// addGroupBy($groupby) with an array
    pub fn add_group_by_list(&mut self, groupby: Vec<String>) -> &mut Self {
        self.groupby.extend(groupby);
        self
    }

    /// addGroupBy($groupby) with a string
    pub fn add_group_by(&mut self, groupby: &str) -> &mut Self {
        if !groupby.is_empty() && groupby != "0" {
            self.groupby.push(groupby.into());
        }
        self
    }

    /// setHaving($having)
    pub fn set_having(&mut self, having: Predicates) -> Result<&mut Self, String> {
        self.having.clear();
        self.add_having(having)
    }

    /// addHaving($having)
    pub fn add_having(&mut self, having: Predicates) -> Result<&mut Self, String> {
        let probe = SQLConditionalExpression::new(vec![], having)?;
        self.having.extend(probe.where_);
        Ok(self)
    }

    /// addHaving([$predicate => $parameters]) of one normalised predicate
    pub fn add_having_condition(&mut self, predicate: &str, parameters: Vec<PhpValue>) -> &mut Self {
        self.having.push(WhereCondition::Predicate(predicate.into(), parameters));
        self
    }

    /// getHaving()
    pub fn get_having(&self) -> &Vec<WhereCondition> {
        &self.having
    }

    /// getHavingParameterised(&$parameters)
    pub fn get_having_parameterised(&self, parameters: &mut Vec<PhpValue>) -> Vec<String> {
        let (conditions, params) = SQLConditionalExpression::split_query_parameters(&self.having);
        *parameters = params;
        conditions
    }

    /// addUnion(SQLSelect $query, ?string $type = null)
    pub fn add_union(&mut self, query: SQLSelect, kind: Option<&str>) -> Result<&mut Self, String> {
        if let Some(k) = kind.filter(|k| !k.is_empty()) {
            if k != UNION_ALL && k != UNION_DISTINCT {
                return Err("LogicException: Union $type must be one of the constants UNION_ALL or UNION_DISTINCT.".into());
            }
        }
        self.union.push((query, kind.map(String::from)));
        Ok(self)
    }

    /// getUnions()
    pub fn get_unions(&self) -> &Vec<(SQLSelect, Option<String>)> {
        &self.union
    }

    /// addWith(string $name, SQLSelect $query, array $cteFields = [], bool $recursive = false)
    pub fn add_with(&mut self, name: &str, query: SQLSelect, cte_fields: Vec<String>, recursive: bool) -> Result<&mut Self, String> {
        if self.with.iter().any(|w| w.name == name) {
            return Err(format!("LogicException: WITH clause with name '{name}' already exists."));
        }
        self.with.push(With { name: name.into(), cte_fields, query, recursive });
        Ok(self)
    }

    /// getWith()
    pub fn get_with(&self) -> &Vec<With> {
        &self.with
    }

    /// getGroupBy()
    pub fn get_group_by(&self) -> &Vec<String> {
        &self.groupby
    }

    /// getSelect(): alias => field
    pub fn get_select(&self) -> &Vec<(String, String)> {
        &self.select
    }

    /// `$this->select` to rearrange (the manipulators' fields go first)
    pub fn select_mut(&mut self) -> &mut Vec<(String, String)> {
        &mut self.select
    }

    /// canSortBy($fieldName)
    pub fn can_sort_by(&self, field_name: &str) -> bool {
        let field_name = SORT_SUFFIX.replace(field_name, "");
        self.select.iter().any(|(a, _)| *a == field_name)
    }

    /// the first value of the first row
    fn value_of(rows: &Rows) -> PhpValue {
        rows.first().and_then(|r| r.first()).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null)
    }

    /// unlimitedRowCount($column = null)
    pub fn unlimited_row_count(&self, ds: &DataStore, column: Option<&str>) -> Result<i64, String> {
        if !self.having.is_empty() {
            return Ok(self.execute(ds)?.len() as i64);
        }
        let mut clone = self.clone();
        clone.limit = Limit::None;
        clone.orderby.clear();
        match column.filter(|c| !c.is_empty()) {
            None => {
                if !self.groupby.is_empty() {
                    let (inner_sql, inner_parameters) = clone.sql();
                    let mut count_query = SQLSelect::create(&["count(*)"], "", vec![])?;
                    count_query.cond.set_from(vec![(Key::Int(0), FromItem::Table(format!("({inner_sql}) all_distinct")))]);
                    let (sql, _) = count_query.sql();
                    let rows = ds.prepared(&sql, &inner_parameters)?;
                    return Ok(Self::value_of(&rows).to_int());
                }
                clone.set_select(&["count(*)"]);
            }
            Some(column) => {
                clone.set_select(&[&format!("count({column})")]);
            }
        }
        clone.groupby.clear();
        Ok(Self::value_of(&clone.execute(ds)?).to_int())
    }

    /// count($column = null)
    pub fn count(&self, ds: &DataStore, column: Option<&str>) -> Result<i64, String> {
        let column = if !self.having.is_empty() {
            return Ok(self.execute(ds)?.len() as i64);
        } else {
            match column.filter(|c| !c.is_empty()) {
                Some(c) => c.to_string(),
                None if !self.groupby.is_empty() => format!("DISTINCT {}", self.groupby.join(", ")),
                None => "*".into(),
            }
        };
        let mut clone = self.clone();
        clone.select = vec![("Count".into(), format!("count({column})"))];
        clone.limit = Limit::None;
        clone.orderby.clear();
        clone.groupby.clear();
        let count = Self::value_of(&clone.execute(ds)?).to_int();
        if let Limit::Array { start, limit } = self.limit {
            if let Some(limit) = limit.filter(|l| count >= start + l) {
                return Ok(limit);
            }
            return Ok((count - start).max(0));
        }
        Ok(count)
    }

    /// aggregate($column, $alias = null)
    pub fn aggregate(&self, column: &str, alias: Option<&str>) -> SQLSelect {
        let mut clone = self.clone();
        if self.limit.is_set() {
            clone.limit = self.limit.clone();
            clone.orderby = self.orderby.clone();
        } else {
            clone.orderby.clear();
        }
        clone.groupby = self.groupby.clone();
        match alias.filter(|a| !a.is_empty()) {
            Some(alias) => {
                clone.select.clear();
                clone.select_field(column, Some(alias));
            }
            None => {
                clone.set_select(&[column]);
            }
        }
        clone
    }

    /// firstRow()
    pub fn first_row(&self) -> SQLSelect {
        let mut query = self.clone();
        let offset = self.limit.start();
        query.limit = Limit::Array { start: offset, limit: Some(1) };
        query
    }

    /// lastRow()
    pub fn last_row(&self, ds: &DataStore) -> Result<SQLSelect, String> {
        let mut query = self.clone();
        let offset = self.limit.start();
        let index = (self.count(ds, None)? + offset - 1).max(0);
        query.limit = Limit::Array { start: index, limit: Some(1) };
        Ok(query)
    }

    /// setUseCache(bool $useCache, string $namespace = 'default')
    pub fn set_use_cache(&mut self, use_cache: bool, namespace: &str) -> &mut Self {
        self.use_cache = use_cache;
        self.cache_namespace = namespace.into();
        self
    }

    /// execute(): the rows (from the cache when it is used)
    pub fn execute(&self, ds: &DataStore) -> Result<Rows, String> {
        let (sql, parameters) = self.sql();
        Self::execute_sql(ds, &sql, &parameters, self.use_cache, &self.cache_namespace)
    }

    /// The body of execute() for SQL already built: the rows of `sql`, read from and stored in the
    /// query cache of `namespace` when `use_cache` is set (the cache key is getCacheKey($sql, $parameters))
    pub fn execute_sql(ds: &DataStore, sql: &str, parameters: &[PhpValue], use_cache: bool, namespace: &str) -> Result<Rows, String> {
        if !use_cache {
            return ds.prepared(sql, parameters);
        }
        let cache_key = SQLSelect::default().get_cache_key(Some(sql), parameters);
        if let Some(rows) = CACHED_QUERIES.with(|c| c.borrow().get(namespace).and_then(|n| n.get(&cache_key)).cloned()) {
            return Ok(rows);
        }
        let rows = ds.prepared(sql, parameters)?;
        CACHED_QUERIES.with(|c| c.borrow_mut().entry(namespace.to_string()).or_default().insert(cache_key, rows.clone()));
        Ok(rows)
    }

    /// getCacheKey(?string $sql = null, array $parameters = []): sha1 of the SQL and the serialized parameters
    pub fn get_cache_key(&self, sql: Option<&str>, parameters: &[PhpValue]) -> String {
        let (sql, parameters) = match sql.filter(|s| !s.is_empty()) {
            Some(s) => (s.to_string(), parameters.to_vec()),
            None => self.sql(),
        };
        let mut serialized = String::new();
        PhpValue::list(parameters).serialize(&mut serialized);
        let mut bytes = sql.into_bytes();
        bytes.push(b'_');
        bytes.extend_from_slice(&crate::php_serialize::php_string_to_bytes(&serialized));
        Sha1::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// sql(&$parameters): the built SQL with the text replacements (empty for an empty query)
    pub fn sql(&self) -> (String, Vec<PhpValue>) {
        match SQLExpressionTrait::sql(self) {
            Ok(Some(r)) => r,
            _ => (String::new(), vec![]),
        }
    }

    // ---- SQLExpression's and SQLConditionalExpression's methods, on the query

    /// replaceText($old, $new)
    pub fn replace_text(&mut self, old: &str, new: &str) -> &mut Self {
        SQLExpressionTrait::replace_text(self, old, new);
        self
    }

    /// renameTable($old, $new)
    pub fn rename_table(&mut self, old: &str, new: &str) -> &mut Self {
        SQLExpressionTrait::rename_table(self, old, new);
        self
    }

    /// addWhere() of one predicate with its parameters (`[$predicate => $parameters]`)
    pub fn add_where(&mut self, predicate: &str, parameters: Vec<PhpValue>) -> &mut Self {
        let condition = WhereCondition::Predicate(predicate.into(), parameters);
        self.cond.where_.push(condition);
        self
    }

    /// addLeftJoin($table, $onPredicate, $tableAlias = null, $order = 20, $parameters = [])
    pub fn add_left_join(&mut self, table: &str, on: &str, alias: Option<&str>, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.cond.add_left_join(table, on, alias.unwrap_or(""), order, parameters);
        self
    }

    /// addInnerJoin()
    pub fn add_inner_join(&mut self, table: &str, on: &str, alias: Option<&str>, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.cond.add_inner_join(table, on, alias.unwrap_or(""), order, parameters);
        self
    }

    /// addRightJoin()
    pub fn add_right_join(&mut self, table: &str, on: &str, alias: Option<&str>, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.cond.add_right_join(table, on, alias.unwrap_or(""), order, parameters);
        self
    }

    /// setJoinFilter($table, $filter)
    pub fn set_join_filter(&mut self, alias: &str, filter: &str) -> &mut Self {
        self.cond.set_join_filter(alias, filter);
        self
    }

    /// the keys of getFrom(): the aliases in order
    pub fn get_from_aliases(&self) -> Vec<String> {
        self.cond
            .get_from()
            .iter()
            .map(|(k, _)| match k {
                Key::Str(s) => s.clone(),
                Key::Int(i) => i.to_string(),
            })
            .collect()
    }

    /// setFrom($table): the query reads from one table
    pub fn set_from(&mut self, from: &str) -> &mut Self {
        self.cond.set_from_str(from);
        self
    }
}

impl SQLExpressionTrait for SQLSelect {
    fn expression(&self) -> &SQLExpression {
        &self.cond.expression
    }
    fn expression_mut(&mut self) -> &mut SQLExpression {
        &mut self.cond.expression
    }
    /// isEmpty(): no fields, or `*` without a table
    fn is_empty(&self) -> bool {
        self.select.is_empty() || (self.cond.get_from().is_empty() && self.select.iter().any(|(a, _)| a == "*"))
    }
    fn query_ref(&self) -> SQLQueryRef<'_> {
        SQLQueryRef::Select(self)
    }
}

/// DBQueryBuilder::buildSelectQuery() and its fragments
impl DBQueryBuilder {
    /// buildSelectQuery(): in parentheses when there are unions
    pub fn build_select_query(query: &SQLSelect, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let needs_parenthesis = !query.get_unions().is_empty();
        let nl = Self::get_separator();
        let mut sql = String::new();
        if needs_parenthesis {
            sql.push_str(&format!("({nl}"));
        }
        sql.push_str(&Self::build_with_fragment(query, parameters)?);
        sql.push_str(&Self::build_select_fragment(query));
        sql.push_str(&Self::build_from_fragment(&query.cond, parameters)?);
        sql.push_str(&Self::build_where_fragment(&query.cond, parameters));
        sql.push_str(&Self::build_group_by_fragment(query));
        sql.push_str(&Self::build_having_fragment(query, parameters));
        sql.push_str(&Self::build_order_by_fragment(query));
        sql.push_str(&Self::build_select_limit_fragment(query));
        if needs_parenthesis {
            sql.push_str(&format!("{nl})"));
        }
        sql.push_str(&Self::build_union_fragment(query, parameters)?);
        Ok(sql)
    }

    /// buildWithFragment()
    pub fn build_with_fragment(query: &SQLSelect, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^".*"$"#).unwrap());
        let with = query.get_with();
        if with.is_empty() {
            return Ok(String::new());
        }
        let nl = Self::get_separator();
        let mut clauses = vec![];
        for bits in with {
            let mut clause = if bits.recursive { "RECURSIVE ".to_string() } else { String::new() };
            clause.push_str(&crate::core::convert::symbol2sql(&bits.name, "."));
            if !bits.cte_fields.is_empty() {
                let fields: Vec<String> = bits
                    .cte_fields
                    .iter()
                    .map(|c| if QUOTED.is_match(c) { c.clone() } else { crate::core::convert::symbol2sql(c, ".") })
                    .collect();
                clause.push_str(&format!(" ({})", fields.join(", ")));
            }
            clause.push_str(&format!(" AS ({nl}"));
            clause.push_str(&Self::build_select_query(&bits.query, parameters)?);
            clause.push_str(&format!("{nl})"));
            clauses.push(clause);
        }
        Ok(format!("WITH {}{nl}", clauses.join(&format!(",{nl}"))))
    }

    /// buildSelectFragment()
    pub fn build_select_fragment(query: &SQLSelect) -> String {
        let clauses: Vec<String> = query
            .get_select()
            .iter()
            .map(|(alias, field)| {
                let field_alias = format!("\"{alias}\"");
                if alias == field || field.ends_with(&field_alias) {
                    field.clone()
                } else {
                    format!("{field} AS {field_alias}")
                }
            })
            .collect();
        let mut text = "SELECT ".to_string();
        if query.get_distinct() {
            text.push_str("DISTINCT ");
        }
        text + &clauses.join(", ")
    }

    /// buildOrderByFragment()
    pub fn build_order_by_fragment(query: &SQLSelect) -> String {
        let order_by = query.get_order_by();
        if order_by.is_empty() {
            return String::new();
        }
        let statements: Vec<String> = order_by.iter().map(|(clause, dir)| format!("{clause} {dir}").trim().to_string()).collect();
        format!("{}ORDER BY {}", Self::get_separator(), statements.join(", "))
    }

    /// buildGroupByFragment()
    pub fn build_group_by_fragment(query: &SQLSelect) -> String {
        let group_by = query.get_group_by();
        if group_by.is_empty() {
            return String::new();
        }
        format!("{}GROUP BY {}", Self::get_separator(), group_by.join(", "))
    }

    /// buildHavingFragment()
    pub fn build_having_fragment(query: &SQLSelect, parameters: &mut Vec<PhpValue>) -> String {
        let mut having_parameters = vec![];
        let having = query.get_having_parameterised(&mut having_parameters);
        if having.is_empty() {
            return String::new();
        }
        let connective = query.cond.get_connective();
        parameters.extend(having_parameters);
        let nl = Self::get_separator();
        format!("{nl}HAVING ({})", having.join(&format!("){nl}{connective} (")))
    }

    /// buildUnionFragment()
    pub fn build_union_fragment(query: &SQLSelect, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let nl = Self::get_separator();
        let mut out = String::new();
        for (union_query, union_type) in query.get_unions() {
            out.push_str(&format!("{nl}UNION"));
            if let Some(t) = union_type.as_deref().filter(|t| !t.is_empty()) {
                out.push_str(&format!(" {t}"));
            }
            out.push_str(&format!("{nl}({nl}{}{nl})", Self::build_select_query(union_query, parameters)?));
        }
        Ok(out)
    }

    /// MySQLQueryBuilder::buildLimitFragment()
    pub fn build_select_limit_fragment(query: &SQLSelect) -> String {
        match query.get_limit() {
            Limit::None => String::new(),
            Limit::Literal(l) => format!("{}LIMIT {l}", Self::get_separator()),
            Limit::Array { start, limit } => crate::orm::connect::my_sql_query_builder::MySQLQueryBuilder::build_limit_fragment(*limit, Some(*start)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::queries::sql_conditional_expression::pred;

    #[test]
    fn select_sql() {
        let mut q = SQLSelect::create(&["\"SiteTree\".\"ID\"", "\"Title\""], "\"SiteTree\"", vec![pred("\"ParentID\"", PhpValue::Int(0))]).unwrap();
        q.add_left_join("Page", "\"Page\".\"ID\" = \"SiteTree\".\"ID\"", None, 20, vec![]);
        q.add_order_by("\"Sort\" DESC, LENGTH(\"Title\")", None);
        q.set_limit(Some(10), 5).unwrap();
        q.set_distinct(true);
        let (sql, p) = q.sql();
        assert_eq!(
            sql,
            "SELECT DISTINCT \"SiteTree\".\"ID\", \"Title\", LENGTH(\"Title\") AS \"_SortColumn0\"\n FROM \"SiteTree\" LEFT JOIN \"Page\" ON \"Page\".\"ID\" = \"SiteTree\".\"ID\"\n WHERE (\"ParentID\" = ?)\n ORDER BY \"Sort\" DESC, \"_SortColumn0\" DESC\n LIMIT 10 OFFSET 5"
        );
        assert_eq!(p, vec![PhpValue::Int(0)]);
        assert_eq!(q.get_order_by(), vec![("\"Sort\"".to_string(), "DESC".to_string()), ("\"_SortColumn0\"".into(), "DESC".into())]);
        assert!(q.can_sort_by("Title DESC"));
        q.reverse_order_by();
        assert_eq!(q.get_order_by()[0].1, "ASC");
        let a = q.aggregate("MAX(\"ID\")", Some("M"));
        assert_eq!(a.get_select(), &vec![("M".to_string(), "MAX(\"ID\")".to_string())]);
        assert_eq!(q.first_row().get_limit(), &Limit::Array { start: 5, limit: Some(1) });
        assert!(q.set_limit(Some(-1), 0).is_err());
        q.set_limit(None, 3).unwrap();
        assert!(q.sql().0.ends_with("LIMIT 18446744073709551615 OFFSET 3"));
        q.set_limit_str("3, 7");
        assert_eq!(q.get_limit(), &Limit::Array { start: 3, limit: Some(7) });
        q.set_limit_str("7 offset 2");
        assert_eq!(q.get_limit(), &Limit::Array { start: 2, limit: Some(7) });
        assert!(q.add_union(SQLSelect::default(), Some("X")).is_err());
    }

    #[test]
    fn union_with_having() {
        let mut a = SQLSelect::create(&["\"ID\""], "\"A\"", vec![]).unwrap();
        let b = SQLSelect::create(&["\"ID\""], "\"B\"", vec![]).unwrap();
        a.add_union(b.clone(), Some(UNION_ALL)).unwrap();
        a.add_with("cte", b, vec!["ID".into()], true).unwrap();
        a.add_group_by("\"ID\"");
        a.add_having(vec![pred("COUNT(*) > ?", PhpValue::Int(1))]).unwrap();
        let (sql, p) = a.sql();
        assert_eq!(
            sql,
            "(\n WITH RECURSIVE \"cte\" (\"ID\") AS (\n SELECT \"ID\"\n FROM \"B\" \n )\n SELECT \"ID\"\n FROM \"A\" \n GROUP BY \"ID\"\n HAVING (COUNT(*) > ?)\n )\n UNION ALL\n (\n SELECT \"ID\"\n FROM \"B\" \n )"
        );
        assert_eq!(p, vec![PhpValue::Int(1)]);
        assert!(SQLSelect::default().sql().0.is_empty());
        assert_eq!(split_outside_parens("a, IF(b, c), d"), vec!["a", " IF(b, c)", " d"]);
    }
}
