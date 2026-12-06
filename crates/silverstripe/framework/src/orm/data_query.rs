//! `SilverStripe\ORM\DataQuery`: the query state of a DataList (filters, sort, limit, joins, GROUP BY,
//! HAVING, unions, CTEs, selected fields, query params, manipulators) and its finalisation into an
//! SQLSelect (getFinalisedQuery()): the base table joined with the tables of the class ancestry,
//! `ClassName IN (…)` for a subclass, then augmentSQL() of the extensions. DataList::alterDataQuery()
//! changes it; the list's own methods are wrappers around it as in PHP.

use crate::orm::data_object::OrmError;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::queries::sql_select::SQLSelect;
use crate::orm::{DataStore, Stage};
use crate::php_serialize::PhpValue;

#[derive(Clone, Debug)]
pub(crate) enum Filter {
    Exact { field: String, value: PhpValue, negate: bool },
    /// ExactMatchFilter with an array value (manyFilter)
    In { field: String, values: Vec<PhpValue> },
    /// DataList::where(): a raw predicate
    Raw { predicate: String, params: Vec<PhpValue> },
}

/// DataList::leftJoin() / innerJoin()
#[derive(Clone, Debug)]
pub(crate) struct Join {
    kind: &'static str,
    table: String,
    on: String,
    alias: Option<String>,
    order: i32,
    /// the class of a relation join: its table is the one of the reading stage (getJoinTableName())
    class: Option<String>,
}

/// filterOrExcludeByQuery(): the subquery joined as `alias` and whether it excludes
#[derive(Clone, Debug)]
pub(crate) struct ByQuery {
    list: Box<DataQuery>,
    exclude: bool,
    field_to_filter_by: String,
    field_from_other_list: String,
    alias: String,
    /// the joins and the filters the query had when it was called: its join and its predicate come
    /// after those (PHP adds them to the query at once)
    join_pos: usize,
    filter_pos: usize,
}

/// A query given to DataQuery::union(): another DataQuery (finalised with this one) or an SQLSelect
#[derive(Clone, Debug)]
pub(crate) enum UnionQuery {
    /// a DataQuery
    DataQuery(Box<DataQuery>),
    /// an SQLSelect, used as it is
    Select(Box<SQLSelect>),
}

#[derive(Clone, Debug)]
pub struct DataQuery {
    /// protected $dataClass
    pub(crate) class: String,
    /// the WHERE conditions (ExactMatchFilter conditions and raw where() predicates)
    pub(crate) filters: Vec<Filter>,
    pub(crate) sort: Vec<(String, String)>,
    pub(crate) limit: Option<usize>,
    /// Versioned.stage query param (get_by_stage); None = the current reading stage
    pub(crate) stage: Option<Stage>,
    /// protected $queryParams (setQueryParam())
    pub(crate) query_params: Vec<(String, String)>,
    pub(crate) joins: Vec<Join>,
    /// groupby()
    pub(crate) group_by: Vec<String>,
    /// having()
    pub(crate) having: Vec<(String, Vec<PhpValue>)>,
    /// filterByQuery() / excludeByQuery(): left joins onto the subquery of another query
    pub(crate) by_query: Vec<ByQuery>,
    /// union(): (the other query, UNION type)
    pub(crate) unions: Vec<(UnionQuery, Option<String>)>,
    /// private array $dataQueryManipulators (pushQueryManipulator())
    pub(crate) manipulators: Vec<std::rc::Rc<dyn crate::orm::data_query_manipulator::DataQueryManipulator>>,
    /// the sort is the class's default_sort (initialiseQuery()); sort() replaces it
    pub(crate) sort_is_default: bool,
    /// distinct()
    pub(crate) distinct: bool,
    /// limit($length, $offset): the offset
    pub(crate) offset: usize,
    /// addSelectFromTable(): (table, fields)
    pub(crate) select_from_table: Vec<(String, Vec<String>)>,
    /// selectField(): (expression, alias)
    pub(crate) select_fields: Vec<(String, Option<String>)>,
    /// private $allowCollidingFieldStatements
    pub(crate) allow_colliding_field_statements: bool,
    /// private bool $useCache: the query results are cached per data class
    pub(crate) use_cache: bool,
    /// sort() with a raw ORDER BY (DataList::orderBy()) and how often reverseSort() flipped it
    pub(crate) raw_order_by: Option<(String, bool)>,
    /// with(): (name, the query, cteFields, recursive)
    pub(crate) with: Vec<(String, DataQuery, Vec<String>, bool)>,
    /// setQueriedColumns() (column() / lazy loading: only these columns are selected)
    pub(crate) queried_columns: Option<Vec<String>>,
}

impl DataQuery {
    /// __construct($dataClass) and initialiseQuery(): the class's `default_sort`
    pub fn create(class: &str) -> DataQuery {
        DataQuery {
            class: class.to_string(),
            filters: vec![],
            sort: Self::default_sort_of(class),
            limit: None,
            stage: None,
            query_params: vec![],
            joins: vec![],
            group_by: vec![],
            having: vec![],
            by_query: vec![],
            unions: vec![],
            manipulators: vec![],
            sort_is_default: true,
            distinct: true,
            offset: 0,
            select_from_table: vec![],
            select_fields: vec![],
            allow_colliding_field_statements: false,
            use_cache: false,
            raw_order_by: None,
            with: vec![],
            queried_columns: None,
        }
    }

    /// dataClass()
    pub fn data_class(&self) -> &str {
        &self.class
    }

    /// ExactMatchFilter::applyOne() / excludeOne(): `"Table"."Field" = ?` (negated: `!= ? OR … IS NULL`)
    pub fn where_exact(&mut self, field: &str, value: PhpValue, negate: bool) -> &mut Self {
        self.filters.push(Filter::Exact { field: field.into(), value, negate });
        self
    }

    /// ExactMatchFilter::applyMany(): `"Table"."Field" IN (…)`
    pub fn where_in(&mut self, field: &str, values: Vec<PhpValue>) -> &mut Self {
        self.filters.push(Filter::In { field: field.into(), values });
        self
    }

    /// the `default_sort` config of a class (nearest in its ancestry) as sort entries: `"Field" DIR`
    /// and `"Table"."Field" DIR` parts
    fn default_sort_of(class: &str) -> Vec<(String, String)> {
        let Some(sort) = DataObjectSchema::ancestry(class).iter().rev().find_map(|c| DataObjectSchema::hooks(c).and_then(|h| h.default_sort_config())) else {
            return vec![];
        };
        let mut out = vec![];
        for part in sort.split(',') {
            let mut it = part.split_whitespace();
            let field = it.next().unwrap_or("").rsplit('.').next().unwrap_or("").trim_matches('"');
            let dir = it.next().unwrap_or("ASC");
            if !field.is_empty() {
                out.push((field.to_string(), dir.to_uppercase()));
            }
        }
        out
    }

    /// DataQuery::initialiseQuery(): the `default_sort` config of the class when the list has no sort
    /// (DataList::create() already starts with it)
    pub fn with_default_sort(&mut self) -> &mut Self {
        if self.sort.is_empty() {
            self.sort = Self::default_sort_of(&self.class);
            self.sort_is_default = true;
        }
        self
    }

    /// sort(null): no ORDER BY
    pub fn without_sort(&mut self) -> &mut Self {
        self.raw_order_by = None;
        self.sort.clear();
        self.sort_is_default = false;
        self
    }

    /// sort('Field', 'ASC'|'DESC'): replaces the default sort, further calls add columns
    pub fn sort(&mut self, field: &str, dir: &str) -> &mut Self {
        self.raw_order_by = None;
        if self.sort_is_default {
            self.sort.clear();
            self.sort_is_default = false;
        }
        self.sort.push((field.into(), dir.to_uppercase()));
        self
    }

    /// DataList::isValidRelationName()
    pub fn is_valid_relation_name(field: &str) -> bool {
        !field.is_empty() && field.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    }

    /// DataList::applyRelation($field, &$columnName, $linearOnly): the relations of the dot path
    /// joined; returns the quoted column name (an invalid name is returned unchanged)
    pub fn apply_relation_field(&mut self, field: &str, linear_only: bool) -> Result<String, String> {
        if !Self::is_valid_relation_name(field) {
            return Ok(field.to_string());
        }
        if !field.contains('.') {
            return Ok(format!("\"{field}\""));
        }
        let mut relations: Vec<String> = field.split('.').map(String::from).collect();
        let field_name = relations.pop().unwrap_or_default();
        let model = self.apply_relation(&relations, linear_only)?;
        let prefix = Self::apply_relation_prefix(&relations);
        DataObjectSchema::sql_column_for_field(&model, &field_name, &prefix).map_err(|e| format!("InvalidArgumentException: {e}"))
    }

    /// DataQuery::ensureSelectContainsOrderbyColumns(): the ORDER BY columns selected and qualified
    fn ensure_select_contains_orderby_columns(&self, q: &mut SQLSelect) {
        let orderby = q.get_order_by();
        if orderby.is_empty() {
            return;
        }
        let mut new_orderby: Vec<(String, String)> = vec![];
        for (k, dir) in &orderby {
            // don't touch functions in the ORDER BY or public function calls selected as fields
            if k.contains('(') {
                new_orderby.push((k.clone(), dir.clone()));
                continue;
            }
            let col = k.trim().replace('"', "");
            let parts: Vec<&str> = col.split('.').collect();
            if col.contains("_SortColumn") {
                new_orderby.push((k.clone(), dir.clone()));
                continue;
            }
            let selects = q.get_select().clone();
            let selected = selects.iter().find(|(a, _)| *a == col).map(|(_, e)| e.clone());
            let single_column = regex::Regex::new(r#"^\s*"?[^.("]+"?\.?"?[^("]*"?\s*$"#).unwrap();
            if let Some(expr) = &selected {
                if !single_column.is_match(expr) {
                    new_orderby.push((format!("\"{col}\""), dir.clone()));
                    continue;
                }
            }
            if parts.len() == 1 {
                let mut qual_col = format!("\"{}\"", parts[0]);
                if let Some(table) = DataObjectSchema::table_for_field(&self.class, parts[0]) {
                    qual_col = format!("\"{table}\".{qual_col}");
                }
                new_orderby.push((qual_col.clone(), dir.clone()));
                if selected.is_none() && !selects.iter().any(|(_, e)| *e == qual_col) {
                    q.select_field(&qual_col, None);
                }
            } else {
                let qual_col = format!("\"{}\"", parts.join("\".\""));
                if !q.get_select().iter().any(|(_, e)| *e == qual_col) {
                    let mut i = 0;
                    let key = loop {
                        let key = format!("\"_SortColumn{i}\"");
                        if !new_orderby.iter().any(|(c, _)| *c == key) && !orderby.iter().any(|(c, _)| *c == key) {
                            break key;
                        }
                        i += 1;
                    };
                    q.select_field(&qual_col, Some(&format!("_SortColumn{i}")));
                    new_orderby.push((key, dir.clone()));
                } else {
                    new_orderby.push((k.clone(), dir.clone()));
                }
            }
        }
        q.set_order_by_pairs(new_orderby.into_iter().map(|(c, d)| (Some(c), d)).collect());
    }

    /// DataQuery::with($name, DataQuery $query, $cteFields, $recursive): a Common Table Expression;
    /// with cteFields only those columns of the query's class are selected
    pub fn with_query(&mut self, name: &str, query: DataQuery, cte_fields: &[&str], recursive: bool) -> &mut Self {
        self.with.push((name.to_string(), query, cte_fields.iter().map(|f| f.to_string()).collect(), recursive));
        self
    }

    /// orderBy($orderBy): a raw ORDER BY (SQLSelect::setOrderBy(); function calls selected as
    /// "_SortColumnN")
    pub fn order_by(&mut self, order_by: &str) -> &mut Self {
        self.sort.clear();
        self.sort_is_default = false;
        self.raw_order_by = Some((order_by.to_string(), false));
        self
    }

    /// reverse() (DataQuery::reverseSort()): every sort direction flipped
    pub fn reverse(&mut self) -> &mut Self {
        if let Some((_, reversed)) = self.raw_order_by.as_mut() {
            *reversed = !*reversed;
        }
        for (_, d) in self.sort.iter_mut() {
            *d = if d == "DESC" { "ASC".into() } else { "DESC".into() };
        }
        self
    }

    /// limit($length, $offset)
    pub fn limit_offset(&mut self, length: Option<usize>, offset: usize) -> &mut Self {
        self.limit = length;
        self.offset = offset;
        self
    }

    /// distinct($value)
    pub fn distinct(&mut self, value: bool) -> &mut Self {
        self.distinct = value;
        self
    }

    /// Limits the query to `n` rows, keeping the offset
    pub fn limit(&mut self, n: usize) -> &mut Self {
        self.limit = Some(n);
        self
    }

    /// Versioned::get_by_stage() / updateListToAlsoIncludeStage(): read the given stage
    pub fn in_stage(&mut self, stage: Stage) -> &mut Self {
        self.stage = Some(stage);
        self
    }

    /// DataList::setDataQueryParam($key, $value)
    pub fn set_data_query_param(&mut self, key: &str, value: &str) -> &mut Self {
        self.query_params.retain(|(k, _)| k != key);
        self.query_params.push((key.into(), value.into()));
        self
    }

    /// DataQuery::getQueryParams() in a reading stage: the params of the data query's creation
    /// (Versioned::augmentDataQueryCreation()), then the list's own; null when none was set
    pub fn get_query_params_in(&self, stage: Stage) -> Option<Vec<(String, String)>> {
        let mut params: Vec<(String, String)> = vec![];
        for e in DataObjectSchema::extensions(&self.class) {
            e.augment_data_query_creation(&mut params, self.stage.unwrap_or(stage));
        }
        for (k, v) in &self.query_params {
            match params.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = v.clone(),
                None => params.push((k.clone(), v.clone())),
            }
        }
        (!params.is_empty()).then_some(params)
    }

    /// DataQuery::removeFilterOn($fieldExpression): drop the WHERE conditions whose predicate contains
    /// the expression (an array: its first key)
    pub fn remove_filter_on(&mut self, field_expression: &str) -> Result<&mut Self, String> {
        let mut probe = self.clone();
        probe.class = DataObjectSchema::base_data_class(&self.class);
        let mut matched = false;
        let mut kept = vec![];
        for f in std::mem::take(&mut self.filters) {
            probe.filters = vec![f.clone()];
            let (wheres, _) = probe.where_predicates(Stage::Draft);
            let predicate = wheres.first().map(|(w, _)| w.clone()).unwrap_or_default();
            if predicate.contains(field_expression) {
                matched = true;
            } else {
                kept.push(f);
            }
        }
        if !matched {
            return Err(format!("InvalidArgumentException: Couldn't find {field_expression} in the query filter."));
        }
        self.filters = kept;
        Ok(self)
    }

    /// DataQuery::selectFromTable($table, $fields): the select replaced by the table's fields (the
    /// class columns are still added when the query is finalised)
    pub fn select_from_table(&mut self, table: &str, fields: &[String]) -> &mut Self {
        self.select_from_table = vec![(table.to_string(), fields.to_vec())];
        self.select_fields.clear();
        self
    }

    /// DataQuery::selectField($fieldExpression, $alias)
    pub fn select_field(&mut self, field_expression: &str, alias: Option<&str>) -> &mut Self {
        self.select_fields.push((field_expression.to_string(), alias.map(str::to_string)));
        self
    }

    /// DataQuery::setAllowCollidingFieldStatements($value)
    pub fn set_allow_colliding_field_statements(&mut self, value: bool) -> &mut Self {
        self.allow_colliding_field_statements = value;
        self
    }

    /// DataQuery::getAllowCollidingFieldStatements()
    pub fn get_allow_colliding_field_statements(&self) -> bool {
        self.allow_colliding_field_statements
    }

    /// DataList::reset($class = '') / DataQuery::reset($class): the cached queries of the class and its
    /// ancestors (superclass queries include records of subclasses), or all of them
    pub fn reset(class: &str) {
        if class.is_empty() {
            SQLSelect::reset("");
            return;
        }
        for c in DataObjectSchema::ancestry(class) {
            SQLSelect::reset(&c);
        }
    }

    /// setUseCache(bool $useCache): cache the query results (SQLSelect::setUseCache with the data class
    /// as the namespace) until DataList::reset() of the class
    pub fn set_use_cache(&mut self, use_cache: bool) -> &mut Self {
        self.use_cache = use_cache;
        self
    }

    /// SQLSelect::execute() of this list's query: the rows, through the query cache when it is used
    pub(crate) fn execute(&self, ds: &DataStore, sql: &str, params: &[PhpValue]) -> Result<Vec<crate::orm::data_object::Record>, OrmError> {
        Ok(SQLSelect::execute_sql(ds, sql, params, self.use_cache, &self.class)?)
    }

    /// DataQuery::getCacheKey(): the cache key of the finalised query
    pub fn get_cache_key(&self, ds: &DataStore) -> Result<String, OrmError> {
        Ok(self.get_finalised_query(None, ds.get_stage())?.get_cache_key(None, &[]))
    }

    /// DataQuery::firstRow(): the first row of the finalised query, executed
    pub fn first_row(&self, ds: &DataStore) -> Result<Option<crate::orm::data_object::Record>, OrmError> {
        let q = self.get_finalised_query(None, ds.get_stage())?.first_row();
        let (sql, params) = q.sql();
        Ok(self.execute(ds, &sql, &params)?.into_iter().next())
    }

    /// DataQuery::lastRow(): the last row of the finalised query, executed
    pub fn last_row(&self, ds: &DataStore) -> Result<Option<crate::orm::data_object::Record>, OrmError> {
        let q = self.get_finalised_query(None, ds.get_stage())?.last_row(ds).map_err(OrmError::db)?;
        let (sql, params) = q.sql();
        Ok(self.execute(ds, &sql, &params)?.into_iter().next())
    }

    /// DataQuery::getQueryParam()
    pub fn get_query_param(&self, key: &str) -> Option<&str> {
        self.query_params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// DataList::where($predicate)
    pub fn where_(&mut self, predicate: &str, params: Vec<PhpValue>) -> &mut Self {
        self.filters.push(Filter::Raw { predicate: predicate.into(), params });
        self
    }

    /// DataList::leftJoin($table, $onClause, $alias = null, $order = 20)
    pub fn left_join(&mut self, table: &str, on: &str, alias: Option<&str>) -> &mut Self {
        self.joins.push(Join { kind: "LEFT", table: table.into(), on: on.into(), alias: alias.map(String::from), order: 20, class: None });
        self
    }

    /// DataList::innerJoin($table, $onClause, $alias = null, $order = 20)
    pub fn inner_join(&mut self, table: &str, on: &str, alias: Option<&str>) -> &mut Self {
        self.joins.push(Join { kind: "INNER", table: table.into(), on: on.into(), alias: alias.map(String::from), order: 20, class: None });
        self
    }

    /// DataList::rightJoin($table, $onClause, $alias = null, $order = 20)
    pub fn right_join(&mut self, table: &str, on: &str, alias: Option<&str>) -> &mut Self {
        self.joins.push(Join { kind: "RIGHT", table: table.into(), on: on.into(), alias: alias.map(String::from), order: 20, class: None });
        self
    }

    /// whereAny($filters): the predicates joined with OR in one WHERE clause
    pub fn where_any(&mut self, predicates: &[(&str, Vec<PhpValue>)]) -> &mut Self {
        if predicates.is_empty() {
            return self;
        }
        let sql = predicates.iter().map(|(p, _)| format!("({p})")).collect::<Vec<_>>().join(" OR ");
        let params = predicates.iter().flat_map(|(_, v)| v.clone()).collect();
        self.where_(&sql, params)
    }

    /// SearchFilter::getDbName(): `"Table"."Field"` of the class that has the field (the plain table;
    /// augmentSQL() renames it for the reading mode)
    pub fn db_name(&self, field: &str) -> String {
        self.field_column(field, Stage::Draft)
    }

    /// the list needs DataQuery's SQLSelect (joins, raw predicates or query params for augmentSQL())
    fn uses_query(&self) -> bool {
        !self.query_params.is_empty()
            || !self.joins.is_empty()
            || !self.group_by.is_empty()
            || !self.having.is_empty()
            || !self.manipulators.is_empty()
            || !self.by_query.is_empty()
            || !self.unions.is_empty()
            || self.filters.iter().any(|f| matches!(f, Filter::Raw { .. }))
            || !self.select_from_table.is_empty()
            || !self.select_fields.is_empty()
            || self.raw_order_by.is_some()
            || !self.with.is_empty()
    }

    /// filterByQuery($query, …) / excludeByQuery($query, …) (filterOrExcludeByQuery()): a left join onto
    /// the subquery selecting the field and the ID of the other query
    pub fn filter_or_exclude_by_query(&mut self, list: &DataQuery, field_to_filter_by: &str, field_from_other_list: &str, exclude: bool) -> Result<&mut Self, String> {
        // DataQuery::filterOrExcludeByQuery()
        if field_from_other_list.is_empty() || field_to_filter_by.is_empty() {
            return Err("InvalidArgumentException: $fieldToFilterBy and $fieldFromOtherList must not be empty strings".into());
        }
        // Alias has to be unique so it doesn't conflict with another alias generated on the same query
        let alias = loop {
            let a = format!("subQueryAlias{}", crate::security::random_generator::RandomGenerator::random_token("md5").unwrap_or_default());
            if !self.is_joined_to(&a) && !self.by_query.iter().any(|b| b.alias == a) {
                break a;
            }
        };
        self.by_query.push(ByQuery {
            list: Box::new(list.clone()),
            exclude,
            field_to_filter_by: field_to_filter_by.into(),
            field_from_other_list: field_from_other_list.into(),
            alias,
            join_pos: self.joins.len(),
            filter_pos: self.filters.len(),
        });
        Ok(self)
    }

    /// DataQuery::union($query, $type)
    pub fn union(&mut self, list: &DataQuery, kind: Option<&str>) -> Result<&mut Self, String> {
        if let Some(k) = kind {
            if k != "ALL" && k != "DISTINCT" {
                return Err("LogicException: Union $type must be one of the constants UNION_ALL or UNION_DISTINCT.".into());
            }
        }
        self.unions.push((UnionQuery::DataQuery(Box::new(list.clone())), kind.map(String::from)));
        Ok(self)
    }

    /// DataQuery::union($query, $type) with an SQLSelect: that query as it is (it is not finalised)
    pub fn union_select(&mut self, query: SQLSelect, kind: Option<&str>) -> Result<&mut Self, String> {
        if let Some(k) = kind {
            if k != "ALL" && k != "DISTINCT" {
                return Err("LogicException: Union $type must be one of the constants UNION_ALL or UNION_DISTINCT.".into());
            }
        }
        self.unions.push((UnionQuery::Select(Box::new(query)), kind.map(String::from)));
        Ok(self)
    }

    /// DataQuery::expressionForField($field): the expression the finalised query selects as `field`
    pub fn expression_for_field(&self, field: &str, stage: Stage) -> Result<Option<String>, OrmError> {
        let q = self.get_finalised_query(None, stage)?;
        if let Some(e) = q.expression_for_field(field) {
            return Ok(Some(e));
        }
        if field == "ID" {
            let base = DataObjectSchema::base_data_class(&self.class);
            return Ok(DataObjectSchema::sql_column_for_field(&base, "ID", "").ok());
        }
        // a field the select lists under no alias (has_one of an extension): its column
        if DataObjectSchema::field_spec(&self.class, field).is_some() {
            return Ok(Some(self.field_column(field, Stage::Draft)));
        }
        Ok(None)
    }

    /// DataQuery::aggregate($expression): the value of the finalised query selecting only the expression
    pub fn aggregate(&self, ds: &DataStore, expression: &str) -> Result<PhpValue, OrmError> {
        let stage = self.stage.unwrap_or(ds.get_stage());
        let (sql, params) = self.get_finalised_query(None, stage)?.aggregate(expression, None).sql();
        let rows = self.execute(ds, &sql, &params)?;
        Ok(rows.into_iter().next().and_then(|r| r.into_iter().next()).map(|(_, v)| v).unwrap_or(PhpValue::Null))
    }

    /// DataQuery::max() / min() / avg() / sum(): `FUNC("Table"."Field")`, `FUNC("Field")` for a field of no table
    fn aggregate_field(&self, ds: &DataStore, function: &str, field: &str) -> Result<PhpValue, OrmError> {
        match DataObjectSchema::table_for_field(&self.class, field) {
            Some(table) => self.aggregate(ds, &format!("{function}(\"{table}\".\"{field}\")")),
            None => self.aggregate(ds, &format!("{function}(\"{field}\")")),
        }
    }

    /// DataList::max($fieldName)
    pub fn max(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        self.aggregate_field(ds, "MAX", field)
    }

    /// DataList::min($fieldName)
    pub fn min(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        self.aggregate_field(ds, "MIN", field)
    }

    /// DataList::avg($fieldName)
    pub fn avg(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        self.aggregate_field(ds, "AVG", field)
    }

    /// DataList::sum($fieldName)
    pub fn sum(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        self.aggregate_field(ds, "SUM", field)
    }

    /// DataQuery::exists(): `SELECT 1 WHERE EXISTS (…)` of the finalised query without DISTINCT and ORDER BY
    /// (and selecting `*` without GROUP BY when it has no HAVING)
    pub fn exists(&self, ds: &DataStore) -> Result<bool, OrmError> {
        let stage = self.stage.unwrap_or(ds.get_stage());
        let mut statement = self.get_finalised_query(None, stage)?;
        statement.set_distinct(false);
        statement.set_order_by_pairs(vec![]);
        if statement.get_having().is_empty() {
            statement.set_select(&["*"]);
            statement.set_group_by(vec![]);
        }
        let (sql, params) = statement.sql();
        let rows = self.execute(ds, &format!("SELECT 1 WHERE EXISTS ({sql})"), &params)?;
        Ok(rows.into_iter().next().and_then(|r| r.into_iter().next()).is_some_and(|(_, v)| v.to_int() == 1))
    }

    /// DataQuery::pushQueryManipulator($manipulator)
    pub fn push_query_manipulator(&mut self, manipulator: std::rc::Rc<dyn crate::orm::data_query_manipulator::DataQueryManipulator>) -> &mut Self {
        self.manipulators.push(manipulator);
        self
    }

    /// DataQuery::getQueryParams()
    pub fn query_params(&self) -> &[(String, String)] {
        &self.query_params
    }

    /// DataQuery::disjunctiveGroup($clause) / conjunctiveGroup($clause): the group's predicates are added
    /// as one WHERE (or HAVING) predicate of the list, joined with OR / AND; an empty group adds nothing
    pub fn sub_group_with(&mut self, connective: &str, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<&mut Self, String> {
        let group = build(DataQuerySubGroup::new(connective, clause)?)?;
        Ok(match group.condition_sql() {
            None => self,
            Some((sql, params)) if group.clause == "HAVING" => self.having(&sql, params),
            Some((sql, params)) => self.where_(&sql, params),
        })
    }

    /// disjunctiveGroup($clause): a group of predicates joined by OR, added as one condition
    pub fn disjunctive_group(&mut self, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<&mut Self, String> {
        self.sub_group_with("OR", clause, build)
    }

    /// conjunctiveGroup($clause): a group of predicates joined by AND, added as one condition
    pub fn conjunctive_group(&mut self, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<&mut Self, String> {
        self.sub_group_with("AND", clause, build)
    }

    /// DataQuery::having($having)
    pub fn having(&mut self, predicate: &str, params: Vec<PhpValue>) -> &mut Self {
        self.having.push((predicate.into(), params));
        self
    }

    /// DataQuery::groupby($groupby)
    pub fn group_by(&mut self, field: &str) -> &mut Self {
        self.group_by.push(field.into());
        self
    }

    /// SQLSelect::isJoinedTo($alias)
    pub fn is_joined_to(&self, alias: &str) -> bool {
        self.joins.iter().any(|j| j.alias.as_deref().unwrap_or(&j.table) == alias)
    }

    fn add_relation_join(&mut self, class: Option<&str>, table: &str, on: String, alias: String) {
        self.joins.push(Join { kind: "LEFT", table: table.into(), on, alias: Some(alias), order: 20, class: class.map(String::from) });
    }

    /// DataQuery::applyRelationPrefix(): `relation_path_` (lowercase), empty for no relation
    pub fn apply_relation_prefix(relation: &[String]) -> String {
        if relation.is_empty() {
            return String::new();
        }
        format!("{}_", relation.join("_").to_lowercase())
    }

    /// DataQuery::applyRelation($relation, $linearOnly): join each relation of the dot path and
    /// return the model class at its end
    pub fn apply_relation(&mut self, relation: &[String], linear_only: bool) -> Result<String, String> {
        let mut model = self.class.clone();
        let mut current: Vec<String> = vec![];
        for rel in relation {
            let parent_prefix = Self::apply_relation_prefix(&current);
            current.push(rel.clone());
            let table_prefix = Self::apply_relation_prefix(&current);
            if let Some(component) = DataObjectSchema::has_one_component(&model, rel) {
                self.join_has_one_relation(&model, rel, &component, &parent_prefix, &table_prefix)?;
                model = component;
                continue;
            }
            if let Some((component, _)) = DataObjectSchema::has_many_component(&model, rel) {
                if linear_only {
                    return Err(format!("InvalidArgumentException: {rel} is not a linear relation on model {model}"));
                }
                self.join_has_many_relation(&model, rel, &component, &parent_prefix, &table_prefix, "has_many")?;
                model = component;
                continue;
            }
            // check belongs_to (like has_many but linear safe)
            if let Some(component) = DataObjectSchema::belongs_to_component(&model, rel, true) {
                self.join_has_many_relation(&model, rel, &component, &parent_prefix, &table_prefix, "belongs_to")?;
                model = component;
                continue;
            }
            if let Some(c) = DataObjectSchema::many_many_component_any(&model, rel).map_err(|e| e.to_string())? {
                if linear_only {
                    return Err(format!("InvalidArgumentException: {rel} is not a linear relation on model {model}"));
                }
                let through = (c.relation_class == "SilverStripe\\ORM\\ManyManyThroughList").then_some(c.join.as_str());
                self.join_many_many_relationship(through, &c.parent_class, &c.child_class, &c.parent_field, &c.child_field, &c.join, &parent_prefix, &table_prefix)?;
                model = c.child_class;
                continue;
            }
            return Err(format!("InvalidArgumentException: {rel} is not a relation on model {model}"));
        }
        Ok(model)
    }

    /// The left joins of the ancestor tables of a joined class (so filters can use inherited fields)
    fn join_ancestry(&mut self, class: &str, joined_table: &str, id_column: &str, prefix: &str) {
        for ancestor in DataObjectSchema::ancestry(class).iter().rev() {
            if !DataObjectSchema::class_has_table(ancestor) {
                continue;
            }
            let ancestor_table = DataObjectSchema::table_name(ancestor);
            if ancestor_table != joined_table {
                let aliased = format!("{prefix}{ancestor_table}");
                self.add_relation_join(Some(ancestor), &ancestor_table, format!("{id_column} = \"{aliased}\".\"ID\""), aliased);
            }
        }
    }

    /// DataQuery::joinHasOneRelation()
    fn join_has_one_relation(&mut self, local_class: &str, local_field: &str, foreign_class: &str, local_prefix: &str, foreign_prefix: &str) -> Result<(), String> {
        if foreign_class == crate::orm::data_object_schema::DATA_OBJECT {
            return Err(format!("InvalidArgumentException: Could not join polymorphic has_one relationship {local_field} on {local_class}"));
        }
        let foreign_base_class = DataObjectSchema::base_data_class(foreign_class);
        let foreign_base_table = DataObjectSchema::table_name(&foreign_base_class);
        // Skip if already joined
        if self.is_joined_to(&format!("{foreign_prefix}{foreign_base_table}")) {
            return Ok(());
        }
        let foreign_id_column = DataObjectSchema::sql_column_for_field(&foreign_base_class, "ID", foreign_prefix).map_err(|e| format!("InvalidArgumentException: {e}"))?;
        let local_column = DataObjectSchema::sql_column_for_field(local_class, &format!("{local_field}ID"), local_prefix).map_err(|e| format!("InvalidArgumentException: {e}"))?;
        self.add_relation_join(Some(&foreign_base_class), &foreign_base_table, format!("{foreign_id_column} = {local_column}"), format!("{foreign_prefix}{foreign_base_table}"));
        self.join_ancestry(foreign_class, &foreign_base_table, &foreign_id_column, foreign_prefix);
        Ok(())
    }

    /// DataQuery::joinHasManyRelation()
    fn join_has_many_relation(&mut self, local_class: &str, local_field: &str, foreign_class: &str, local_prefix: &str, foreign_prefix: &str, kind: &str) -> Result<(), String> {
        if foreign_class.is_empty() || foreign_class == crate::orm::data_object_schema::DATA_OBJECT {
            return Err(format!("InvalidArgumentException: Could not find a has_many relationship {local_field} on {local_class}"));
        }
        let foreign_table = DataObjectSchema::table_name(foreign_class);
        let foreign_aliased = format!("{foreign_prefix}{foreign_table}");
        // Skip if already joined
        if self.is_joined_to(&foreign_aliased) {
            return Ok(());
        }
        let err = |e: String| format!("InvalidArgumentException: {e}");
        let (_, foreign_key, polymorphic) = DataObjectSchema::belongs_to_and_has_many_details(local_class, local_field, kind).map_err(|e| format!("Exception: {e}"))?;
        let local_id_column = DataObjectSchema::sql_column_for_field(local_class, "ID", local_prefix).map_err(err)?;
        let join_expression = if polymorphic {
            let id_column = DataObjectSchema::sql_column_for_field(foreign_class, &format!("{foreign_key}ID"), foreign_prefix).map_err(err)?;
            let class_column = DataObjectSchema::sql_column_for_field(foreign_class, &format!("{foreign_key}Class"), foreign_prefix).map_err(err)?;
            let local_class_column = DataObjectSchema::sql_column_for_field(local_class, "ClassName", local_prefix).map_err(err)?;
            format!("{id_column} = {local_id_column} AND {class_column} = {local_class_column}")
        } else {
            let id_column = DataObjectSchema::sql_column_for_field(foreign_class, &foreign_key, foreign_prefix).map_err(err)?;
            format!("{id_column} = {local_id_column}")
        };
        self.add_relation_join(Some(foreign_class), &foreign_table, join_expression, foreign_aliased.clone());
        // the component's ancestry tables
        for ancestor in DataObjectSchema::ancestry(foreign_class).iter().rev() {
            if !DataObjectSchema::class_has_table(ancestor) {
                continue;
            }
            let ancestor_table = DataObjectSchema::table_name(ancestor);
            if ancestor_table != foreign_table {
                let aliased = format!("{foreign_prefix}{ancestor_table}");
                self.add_relation_join(Some(ancestor), &ancestor_table, format!("\"{foreign_aliased}\".\"ID\" = \"{aliased}\".\"ID\""), aliased);
            }
        }
        Ok(())
    }

    /// DataQuery::joinManyManyRelationship() (a join table, not a `through` class)
    #[allow(clippy::too_many_arguments)]
    fn join_many_many_relationship(
        &mut self,
        through_class: Option<&str>,
        parent_class: &str,
        component_class: &str,
        parent_field: &str,
        component_field: &str,
        relation_table: &str,
        parent_prefix: &str,
        component_prefix: &str,
    ) -> Result<(), String> {
        let err = |e: String| format!("InvalidArgumentException: {e}");
        let component_base_class = DataObjectSchema::base_data_class(component_class);
        let component_base_table = DataObjectSchema::table_name(&component_base_class);
        let component_aliased = format!("{component_prefix}{component_base_table}");
        // a `through` class: its table (of the reading stage), else the join table
        let relation_table = match through_class {
            Some(c) => DataObjectSchema::table_name(c),
            None => relation_table.to_string(),
        };
        let relation_table = relation_table.as_str();
        // Check if already joined to component alias (skip join table for the check)
        if self.is_joined_to(&component_aliased) {
            return Ok(());
        }
        // Join parent class to join table
        let relation_aliased = format!("{component_prefix}{relation_table}");
        let parent_id_column = DataObjectSchema::sql_column_for_field(parent_class, "ID", parent_prefix).map_err(err)?;
        self.add_relation_join(through_class, relation_table, format!("\"{relation_aliased}\".\"{parent_field}\" = {parent_id_column}"), relation_aliased.clone());
        // Join on base table of component class
        let component_id_column = DataObjectSchema::sql_column_for_field(&component_base_class, "ID", component_prefix).map_err(err)?;
        self.add_relation_join(
            Some(&component_base_class),
            &component_base_table,
            format!("\"{relation_aliased}\".\"{component_field}\" = {component_id_column}"),
            component_aliased,
        );
        self.join_ancestry(component_class, &component_base_table, &component_id_column, component_prefix);
        Ok(())
    }

    /// DataQuery::getFinalisedQuery(): the query on the plain (draft) tables, then augmentSQL() of
    /// the extensions, which rename the tables for the reading mode
    pub fn get_finalised_query(&self, select: Option<&str>, stage: Stage) -> Result<SQLSelect, OrmError> {
        let base_class = DataObjectSchema::base_data_class(&self.class);
        let base = DataObjectSchema::table_name(&base_class);
        let table_classes = self.finalised_table_classes();
        let mut cols: Vec<(String, String)> = vec![];
        if let Some(s) = select {
            cols.push((s.to_string(), "_".into()));
        } else {
            // selectFromTable()/addSelectFromTable() and selectField(): selected when the list was built,
            // before the class columns
            let mut built = SQLSelect::new(vec![], &base, &base);
            for (table, fields) in &self.select_from_table {
                for f in fields {
                    built.select_field(&format!("\"{table}\".\"{f}\""), Some(f));
                }
            }
            for (field, alias) in &self.select_fields {
                built.select_field(field, alias.as_deref());
            }
            cols = built.get_select().into_iter().map(|(a, e)| (e.clone(), a.clone())).collect();
            // selectColumnsFromTable(): a column already selected under the name collides
            let mut colliding: Vec<(String, Vec<String>)> = vec![];
            for (c, columns) in &table_classes {
                let t = DataObjectSchema::table_name(c);
                for (f, _) in DataObjectSchema::database_fields_uninherited(c) {
                    if f == "ID" || columns.as_ref().is_some_and(|l| !l.contains(&f)) {
                        continue;
                    }
                    let quoted = format!("\"{t}\".\"{f}\"");
                    if let Some((expression, _)) = cols.iter().find(|(_, a)| *a == f) {
                        match colliding.iter_mut().find(|(n, _)| *n == f) {
                            Some((_, l)) => l.push(quoted),
                            None => colliding.push((f.clone(), vec![expression.clone(), quoted])),
                        }
                    } else {
                        cols.push((quoted, f));
                    }
                }
            }
            // Resolve colliding fields
            for (field, collisions) in colliding {
                let mut case_clauses: Vec<String> = vec![];
                let mut last_clauses: Vec<String> = vec![];
                for collision in &collisions {
                    if let Some(m) = COLLISION_TABLE.captures(collision) {
                        if let Some(collision_class) = DataObjectSchema::table_class(&m[1]) {
                            let class_column = DataObjectSchema::sql_column_for_field(&collision_class, "ClassName", "").map_err(OrmError::invalid_argument)?;
                            let classes: Vec<String> = DataObjectSchema::subclasses_for(&collision_class).iter().map(|c| sql_str(c)).collect();
                            // the ClassName column is on the base table, which is always in the FROM
                            case_clauses.push(format!("WHEN {class_column} IN ({}) THEN {collision}", classes.join(", ")));
                        }
                    } else if self.allow_colliding_field_statements {
                        last_clauses.push(format!("WHEN {collision} IS NOT NULL THEN {collision}"));
                    }
                }
                case_clauses.extend(last_clauses);
                if !case_clauses.is_empty() {
                    let expression = format!("CASE {} ELSE NULL END", case_clauses.join(" "));
                    if let Some(slot) = cols.iter_mut().find(|(_, a)| *a == field) {
                        slot.0 = expression;
                    }
                }
            }
            let mut select_field = |expression: String, alias: &str| match cols.iter_mut().find(|(_, a)| a == alias) {
                Some(slot) => slot.0 = expression,
                None => cols.push((expression, alias.to_string())),
            };
            select_field(format!("\"{base}\".\"ID\""), "ID");
            select_field(
                format!("CASE WHEN \"{base}\".\"ClassName\" IS NOT NULL THEN \"{base}\".\"ClassName\" ELSE {} END", sql_str(&base_class)),
                "RecordClassName",
            );
        }
        let mut q = SQLSelect::new(cols, &base, &base);
        q.set_distinct(true);
        // Apply manipulators before finalising query (their columns are selected before the list's own)
        let own_columns = q.get_select().len();
        for m in &self.manipulators {
            m.before_get_finalised_query(self, stage, &mut q)?;
        }
        let added = q.select_mut().split_off(own_columns);
        q.select_mut().splice(0..0, added);
        for (c, _) in &table_classes {
            let t = DataObjectSchema::table_name(c);
            if t != base {
                q.add_left_join(&t, &format!("\"{t}\".\"ID\" = \"{base}\".\"ID\""), None, 10, vec![]);
            }
        }
        // filterOrExcludeByQuery(): join onto the subquery selecting the field and the ID of the other list
        let mut by_query = vec![];
        for b in &self.by_query {
            let mut sub = b.list.get_finalised_query(None, stage)?;
            let field_expr = b.list.expression_for_field(&b.field_from_other_list, stage)?.unwrap_or_default();
            let id_expr = b.list.expression_for_field("ID", stage)?.unwrap_or_default();
            // selectField() by alias: selecting `ID` twice keeps one column
            sub.set_select(&[]);
            sub.select_field(&field_expr, Some(&b.field_from_other_list));
            sub.select_field(&id_expr, Some("ID"));
            sub.set_order_by_pairs(vec![]);
            let (sub_sql, sub_params) = sub.sql();
            // expressionForField() of this query: its select (the base ID for `ID`)
            let filter_by_expression = q.expression_for_field(&b.field_to_filter_by).unwrap_or_else(|| self.field_column(&b.field_to_filter_by, Stage::Draft));
            let on = format!("{filter_by_expression} <=> \"{}\".\"{}\"", b.alias, b.field_from_other_list);
            let predicate = format!("\"{}\".\"ID\" {}", b.alias, if b.exclude { "IS NULL" } else { "IS NOT NULL" });
            by_query.push((b, format!("({sub_sql})"), on, sub_params, predicate));
        }
        for i in 0..=self.joins.len() {
            for (b, sub_sql, on, sub_params, _) in &by_query {
                if b.join_pos == i {
                    q.add_left_join(sub_sql, on, Some(&b.alias), 20, sub_params.clone());
                }
            }
            let Some(j) = self.joins.get(i) else { break };
            // getJoinTableName(): a relation join reads the table of the current reading stage
            let table = match &j.class {
                Some(c) => DataObjectSchema::stage_table(c, stage),
                None => j.table.clone(),
            };
            if j.kind == "LEFT" {
                q.add_left_join(&table, &j.on, j.alias.as_deref(), j.order, vec![]);
            } else if j.kind == "RIGHT" {
                q.add_right_join(&table, &j.on, j.alias.as_deref(), j.order, vec![]);
            } else {
                q.add_inner_join(&table, &j.on, j.alias.as_deref(), j.order, vec![]);
            }
        }
        q.add_group_by_list(self.group_by.clone());
        for (h, p) in &self.having {
            q.add_having_condition(h, p.clone());
        }
        // union(): the other query (DataQuery::query(), before it is finalised)
        for (list, kind) in &self.unions {
            let union_query = match list {
                UnionQuery::DataQuery(list) => list.get_finalised_query(None, stage)?,
                UnionQuery::Select(query) => (**query).clone(),
            };
            q.add_union(union_query, kind.as_deref()).map_err(|e| OrmError::logic(e.trim_start_matches("LogicException: ")))?;
        }
        // with(): the WITH clauses (a DataQuery is finalised; cteFields select only those columns)
        for (name, list, cte_fields, recursive) in &self.with {
            let mut query = list.get_finalised_query(None, stage)?;
            if !cte_fields.is_empty() {
                let mut fields = vec![];
                for col in cte_fields {
                    fields.push(DataObjectSchema::sql_column_for_field(&list.class, col, "").map_err(|e| OrmError::invalid_argument(e))?);
                }
                query.set_select(&fields.iter().map(String::as_str).collect::<Vec<_>>());
            }
            q.add_with(name, query, cte_fields.clone(), *recursive).map_err(OrmError::from)?;
        }
        let (wheres, params) = self.where_predicates(Stage::Draft);
        let mut params = params.into_iter();
        let where_count = wheres.len();
        for (i, (w, n)) in wheres.into_iter().enumerate() {
            for (b, .., predicate) in &by_query {
                if b.filter_pos == i {
                    q.add_where(predicate, vec![]);
                }
            }
            q.add_where(&w, params.by_ref().take(n).collect());
        }
        // the predicates of filterOrExcludeByQuery() calls after the last filter (before the ClassName
        // filter of getFinalisedQuery(), when there is one)
        for (b, .., predicate) in &by_query {
            if b.filter_pos >= where_count {
                q.add_where(predicate, vec![]);
            }
        }
        // ensureSelectContainsOrderbyColumns(): a column of another table (a relation) is selected
        // as "_SortColumnN"
        let mut sort_column = 0;
        let mut order_by: Vec<(Option<String>, String)> = vec![];
        for (f, d) in &self.sort {
            let col = self.field_column(f, Stage::Draft);
            if col.contains("\".\"") && !col.contains('(') && !q.get_select().iter().any(|(_, e)| *e == col) {
                let key = format!("_SortColumn{sort_column}");
                sort_column += 1;
                q.select_field(&col, Some(&key));
                order_by.push((Some(format!("\"{key}\"")), d.clone()));
                continue;
            }
            order_by.push((Some(col), d.clone()));
        }
        q.add_order_by_pairs(order_by);
        if let Some((raw, reversed)) = &self.raw_order_by {
            q.set_order_by(raw, None);
            if *reversed {
                q.reverse_order_by();
            }
            self.ensure_select_contains_orderby_columns(&mut q);
        }
        q.set_limit(self.limit.map(|l| l as i64), self.offset as i64).map_err(OrmError::db)?;
        q.set_distinct(self.distinct);
        // the reading mode of the list: Versioned::augmentDataQueryCreation() sets the current stage
        let mut qp = self.query_params.clone();
        if !qp.iter().any(|(k, _)| k == "Versioned.mode") {
            qp.push(("Versioned.mode".into(), "stage".into()));
            qp.push(("Versioned.stage".into(), self.stage.unwrap_or(stage).name().into()));
        }
        for e in DataObjectSchema::extensions(&self.class) {
            e.augment_sql(&mut q, &qp, &self.class)?;
        }
        // Apply post-finalisation manipulations
        for m in &self.manipulators {
            m.after_get_finalised_query(self, &mut q);
        }
        Ok(q)
    }

    /// DataList::setQueriedColumns($queriedColumns)
    pub fn set_queried_columns(&mut self, columns: Option<Vec<String>>) -> &mut Self {
        self.queried_columns = columns;
        self
    }

    /// getFinalisedQuery(): the table classes queried and the columns selected from each (None:
    /// all). Without queried columns the ancestors with a table (subclass tables are lazy loaded);
    /// with them (and the fixed fields and the columns the WHERE refers to) also the subclasses
    /// that have one of the columns
    fn finalised_table_classes(&self) -> Vec<(String, Option<Vec<String>>)> {
        let ancestors: Vec<String> = DataObjectSchema::ancestry(&self.class).into_iter().filter(|c| DataObjectSchema::class_has_table(c)).collect();
        let Some(queried) = self.queried_columns.as_ref().filter(|q| !q.is_empty()) else {
            return ancestors.into_iter().map(|c| (c, None)).collect();
        };
        let mut queried = queried.clone();
        // Add fixed fields to the query (ID is a special case and gets added separately later)
        for f in ["ClassName", "LastEdited", "Created"] {
            queried.push(f.to_string());
        }
        // Ensure that any filtered columns are included in the selected columns
        static WHERE_COLUMN: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new(r#"(?:"(?<table>[^"]+)"\.)?"(?<column>[^"]+)"(?:[^\.]|$)"#).unwrap());
        let (wheres, _) = self.where_predicates(Stage::Draft);
        for (w, _) in wheres {
            for m in WHERE_COLUMN.captures_iter(&w) {
                let column = m["column"].to_string();
                if !queried.contains(&column) {
                    queried.push(column);
                }
            }
        }
        // Specifying certain columns allows joining of child tables (ClassInfo::dataClassesFor())
        let mut classes = ancestors.clone();
        for c in DataObjectSchema::subclasses_for(&self.class) {
            if DataObjectSchema::class_has_table(&c) && !classes.contains(&c) {
                classes.push(c);
            }
        }
        classes
            .into_iter()
            .filter_map(|c| {
                let fields: Vec<String> = DataObjectSchema::database_fields_uninherited(&c).into_iter().map(|(f, _)| f).filter(|f| f != "ID").collect();
                let select: Vec<String> = queried.iter().filter(|q| fields.contains(q)).cloned().collect();
                // a subclass without any explicitly requested columns is omitted
                if !ancestors.contains(&c) && select.is_empty() {
                    return None;
                }
                Some((c, Some(select)))
            })
            .collect()
    }

    /// the tables of the finalised query (DataObject::delete(): `queriedTables()`)
    pub fn finalised_tables_in(&self, stage: Stage) -> Vec<String> {
        self.finalised_table_classes().into_iter().map(|(c, _)| DataObjectSchema::stage_table(&c, stage)).collect()
    }

    /// the tables queried: ancestry tables (base first), then the tables of subclasses
    pub fn queried_tables(&self) -> Vec<String> {
        self.queried_tables_in(Stage::Draft)
    }

    /// the tables queried in a reading stage (SQLSelect::queriedTables() after augmentSQL)
    pub fn queried_tables_in(&self, stage: Stage) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let anc = DataObjectSchema::ancestry(&self.class);
        let subs = DataObjectSchema::subclasses_for(&self.class);
        for c in anc.iter().chain(subs.iter()) {
            if DataObjectSchema::class_has_table(c) {
                let t = DataObjectSchema::stage_table(c, stage);
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
        out
    }

    /// the table of a field of the queried classes
    fn field_column(&self, field: &str, stage: Stage) -> String {
        // a quoted column of sort(): "Field" is qualified (ensureSelectContainsOrderbyColumns()),
        // "table"."Field" is used as it is
        if let Some(inner) = field.strip_prefix('"').and_then(|f| f.strip_suffix('"')) {
            if inner.contains('"') {
                return field.to_string();
            }
            return self.field_column(inner, stage);
        }
        let base_class = DataObjectSchema::base_data_class(&self.class);
        let base = DataObjectSchema::stage_table(&base_class, stage);
        if field == "ID" {
            return format!("\"{base}\".\"ID\"");
        }
        // tableForField() of the list's class: its ancestry (a subclass field stays unqualified)
        let anc = DataObjectSchema::ancestry(&self.class);
        for c in anc.iter() {
            if DataObjectSchema::field_spec_uninherited(c, field).is_some() {
                return format!("\"{}\".\"{field}\"", DataObjectSchema::stage_table(c, stage));
            }
        }
        format!("\"{field}\"")
    }

    fn sql(&self, select: Option<&str>, stage: Stage) -> (String, Vec<PhpValue>) {
        let stage = self.stage.unwrap_or(stage);
        let base_class = DataObjectSchema::base_data_class(&self.class);
        let base = DataObjectSchema::stage_table(&base_class, stage);
        let table_classes = self.finalised_table_classes();
        let tables: Vec<String> = table_classes.iter().map(|(c, _)| DataObjectSchema::stage_table(c, stage)).collect();
        let mut cols: Vec<String> = vec![];
        let mut seen: Vec<String> = vec![];
        for (c, columns) in &table_classes {
            let t = DataObjectSchema::stage_table(c, stage);
            for (f, _) in DataObjectSchema::database_fields_uninherited(c) {
                if f == "ID" || seen.contains(&f) || columns.as_ref().is_some_and(|l| !l.contains(&f)) {
                    continue;
                }
                seen.push(f.clone());
                cols.push(format!("\"{t}\".\"{f}\""));
            }
        }
        cols.push(format!("\"{base}\".\"ID\""));
        cols.push(format!(
            "CASE WHEN \"{base}\".\"ClassName\" IS NOT NULL THEN \"{base}\".\"ClassName\" ELSE {} END AS \"RecordClassName\"",
            sql_str(&base_class)
        ));
        let mut sql = format!("SELECT {}{} FROM \"{base}\"", if self.distinct { "DISTINCT " } else { "" }, select.map(|s| s.to_string()).unwrap_or(cols.join(", ")));
        for t in tables.iter().filter(|t| **t != base) {
            sql.push_str(&format!(" LEFT JOIN \"{t}\" ON \"{t}\".\"ID\" = \"{base}\".\"ID\""));
        }
        let (wheres, params) = self.where_predicates(stage);
        let wheres: Vec<String> = wheres.into_iter().map(|(w, _)| format!("({w})")).collect();
        if !wheres.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&wheres.join(" AND "));
        }
        if !self.sort.is_empty() {
            let s: Vec<String> = self.sort.iter().map(|(f, d)| format!("{} {d}", self.field_column(f, stage))).collect();
            sql.push_str(&format!(" ORDER BY {}", s.join(", ")));
        }
        match (self.limit, self.offset) {
            (Some(n), 0) => sql.push_str(&format!(" LIMIT {n}")),
            (Some(n), o) => sql.push_str(&format!(" LIMIT {n} OFFSET {o}")),
            (None, 0) => {}
            (None, o) => sql.push_str(&format!(" LIMIT 18446744073709551615 OFFSET {o}")),
        }
        (sql, params)
    }

    /// the WHERE predicates (each with its number of parameters) and the parameters
    fn where_predicates(&self, stage: Stage) -> (Vec<(String, usize)>, Vec<PhpValue>) {
        let base_class = DataObjectSchema::base_data_class(&self.class);
        let base = DataObjectSchema::stage_table(&base_class, stage);
        let mut params = vec![];
        let mut wheres = vec![];
        for f in &self.filters {
            match f {
                Filter::Exact { field, value, negate } => {
                    let col = self.field_column(field, stage);
                    if *negate {
                        wheres.push((format!("{col} != ? OR {col} IS NULL"), 1));
                    } else {
                        wheres.push((format!("{col} = ?"), 1));
                    }
                    params.push(value.clone());
                }
                Filter::In { field, values } => {
                    let col = self.field_column(field, stage);
                    // the IN list without NULL values; a NULL value adds `OR col IS NULL`
                    let vals: Vec<&PhpValue> = values.iter().filter(|v| !matches!(v, PhpValue::Null)).collect();
                    let has_null = vals.len() != values.len();
                    let mut w = vec![];
                    let n = vals.len();
                    if !vals.is_empty() {
                        w.push(format!("{col} IN ({})", vec!["?"; vals.len()].join(", ")));
                        params.extend(vals.into_iter().cloned());
                    }
                    if has_null {
                        w.push(format!("{col} IS NULL"));
                    }
                    if w.is_empty() {
                        w.push("1=0".into());
                    }
                    wheres.push((w.join(" OR "), n));
                }
                Filter::Raw { predicate, params: p } => {
                    wheres.push((predicate.clone(), p.len()));
                    params.extend(p.iter().cloned());
                }
            }
        }
        // getFinalisedQuery() (after the query's own predicates): querying the base class doesn't filter on the class name
        if self.class != base_class {
            let classes = DataObjectSchema::subclasses_for(&self.class);
            wheres.push((format!("\"{base}\".\"ClassName\" IN ({})", vec!["?"; classes.len()].join(", ")), classes.len()));
            params.extend(classes.into_iter().map(PhpValue::Str));
        }
        (wheres, params)
    }

    /// the SQL of the list and its parameters
    pub(crate) fn finalised_sql(&self, select: Option<&str>, stage: Stage) -> Result<(String, Vec<PhpValue>), OrmError> {
        if self.uses_query() {
            return Ok(self.get_finalised_query(select, stage)?.sql());
        }
        Ok(self.sql(select, stage))
    }

    /// DataQuery::addSelectFromTable($table, $fields)
    pub fn add_select_from_table(&mut self, table: &str, fields: &[String]) -> &mut Self {
        self.select_from_table.push((table.to_string(), fields.to_vec()));
        self
    }

    /// the limit of the query: (length, offset)
    pub fn get_limit(&self) -> (Option<usize>, usize) {
        (self.limit, self.offset)
    }

    /// DataQuery::column('ID')
    pub fn ids(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        // DataQuery::column(): getFinalisedQuery([$field])
        if self.queried_columns.is_none() {
            let mut q = self.clone();
            q.set_queried_columns(Some(vec!["ID".into()]));
            return q.ids(ds);
        }
        let stage = self.stage.unwrap_or(ds.get_stage());
        let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(&self.class));
        // the ORDER BY columns join the select (DataQuery::ensureSelectContainsOrderbyColumns())
        let order: String = self.sort.iter().map(|(f, _)| format!(", {}", self.field_column(f, stage))).collect();
        let sorted_query = self.uses_query() && (!self.sort.is_empty() || self.raw_order_by.is_some());
        let (sql, params) = if sorted_query {
            // the whole select keeps the sort columns; the ID column is read from it
            self.finalised_sql(None, stage)?
        } else if self.uses_query() {
            self.finalised_sql(Some(&format!("\"{base}\".\"ID\"")), stage)?
        } else {
            let base = DataObjectSchema::stage_table(&DataObjectSchema::base_data_class(&self.class), stage);
            self.sql(Some(&format!("\"{base}\".\"ID\"{order}")), stage)
        };
        let rows = self.execute(ds, &sql, &params)?;
        if sorted_query {
            return Ok(rows.iter().filter_map(|r| r.iter().find(|(k, _)| k == "ID")).map(|(_, v)| v.to_int()).collect());
        }
        // the selected ID column ("_"; a manipulator's columns come before it)
        Ok(rows.iter().filter_map(|r| r.iter().find(|(k, _)| k == "_").or_else(|| r.first())).map(|(_, v)| v.to_int()).collect())
    }

    /// column($field): DISTINCT (if set) applies to the field and the ORDER BY columns together
    pub fn column(&self, ds: &DataStore, col_name: &str) -> Result<Vec<PhpValue>, OrmError> {
        // DataQuery::column(): getFinalisedQuery([$field])
        if self.queried_columns.is_none() {
            let mut q = self.clone();
            q.set_queried_columns(Some(vec![col_name.to_string()]));
            return q.column(ds, col_name);
        }
        let stage = self.stage.unwrap_or(ds.get_stage());
        let (sql, params) = if self.uses_query() {
            let field = self.field_column(col_name, Stage::Draft);
            let mut q = self.get_finalised_query(Some(&field), stage)?;
            for (i, (f, _)) in self.sort.iter().enumerate() {
                if *f != col_name {
                    q.select_field(&self.field_column(f, stage), Some(&format!("_{i}")));
                }
            }
            q.sql()
        } else {
            let field = self.field_column(col_name, stage);
            let order: String = self.sort.iter().filter(|(f, _)| f != col_name).map(|(f, _)| format!(", {}", self.field_column(f, stage))).collect();
            self.sql(Some(&format!("{field} AS \"_\"{order}")), stage)
        };
        let rows = self.execute(ds, &sql, &params)?;
        // the selected column "_" (a manipulator's columns come before it)
        Ok(rows.into_iter().filter_map(|r| r.into_iter().find(|(k, _)| k == "_")).map(|(_, v)| v).collect())
    }

    /// the joins of the list as SQLSelect::getFrom() has them: (type, table, alias, on) – the table of a
    /// relation join is the one of the given reading stage
    pub fn join_specs(&self, stage: Stage) -> Vec<(String, String, String, String)> {
        self.joins
            .iter()
            .map(|j| {
                let table = match &j.class {
                    Some(c) => DataObjectSchema::stage_table(c, stage),
                    None => j.table.clone(),
                };
                (j.kind.to_string(), table.clone(), j.alias.clone().unwrap_or(table), j.on.clone())
            })
            .collect()
    }

    /// DataQuery::having() clauses and groupby() fields
    pub fn having_and_group_by(&self) -> (&[(String, Vec<PhpValue>)], &[String]) {
        (&self.having, &self.group_by)
    }

    /// count(): the number of records (the ORDER BY is dropped)
    pub fn count(&self, ds: &DataStore) -> Result<i64, OrmError> {
        // DataQuery::count() drops the ORDER BY
        if !self.sort.is_empty() {
            let mut l = self.clone();
            l.sort.clear();
            return l.count(ds);
        }
        let stage = self.stage.unwrap_or(ds.get_stage());
        let base = DataObjectSchema::stage_table(&DataObjectSchema::base_data_class(&self.class), stage);
        let (sql, params) = if self.uses_query() {
            // DataQuery::count(): SQLSelect::count() of the finalised query, DISTINCT when joined
            let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(&self.class));
            let mut q = self.get_finalised_query(None, stage)?;
            q.set_use_cache(self.use_cache, &self.class);
            let quoted = format!("\"{base}\".\"ID\"");
            let column = if q.get_from_aliases().len() == 1 { quoted } else { format!("DISTINCT {quoted}") };
            return q.count(ds, Some(&column)).map_err(OrmError::from);
        } else {
            self.sql(Some(&format!("\"{base}\".\"ID\"")), stage)
        };
        let rows = self.execute(ds, &format!("SELECT COUNT(*) FROM ({sql}) AS c"), &params)?;
        Ok(rows.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()).unwrap_or(0))
    }
}

static COLLISION_TABLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"^"([^"]+)"\."#).unwrap());

fn sql_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "''"))
}

/// DataQuery_SubGroup: predicates joined by its connective, used as one condition of the parent query
#[derive(Clone, Debug)]
pub struct DataQuerySubGroup {
    connective: String,
    clause: String,
    predicates: Vec<(String, Vec<PhpValue>)>,
}

impl DataQuerySubGroup {
    /// A new group joined by `connective` (AND / OR) for `clause` (WHERE / HAVING)
    pub fn new(connective: &str, clause: &str) -> Result<Self, String> {
        let clause = clause.to_uppercase();
        if clause != "WHERE" && clause != "HAVING" {
            return Err("InvalidArgumentException: $clause must be either WHERE or HAVING".into());
        }
        Ok(DataQuerySubGroup { connective: connective.into(), clause, predicates: vec![] })
    }

    /// where($filter)
    pub fn where_(mut self, predicate: &str, params: Vec<PhpValue>) -> Result<Self, String> {
        if self.clause == "HAVING" {
            return Err("LogicException: Cannot call where() when clause is set to HAVING".into());
        }
        if !predicate.is_empty() {
            self.predicates.push((predicate.into(), params));
        }
        Ok(self)
    }

    /// whereAny($filter): the predicates joined with OR as one predicate
    pub fn where_any(mut self, predicates: &[(&str, Vec<PhpValue>)]) -> Result<Self, String> {
        if self.clause == "HAVING" {
            return Err("LogicException: Cannot call whereAny() when clause is set to HAVING".into());
        }
        if !predicates.is_empty() {
            let sql = predicates.iter().map(|(p, _)| format!("({p})")).collect::<Vec<_>>().join(" OR ");
            self.predicates.push((sql, predicates.iter().flat_map(|(_, v)| v.clone()).collect()));
        }
        Ok(self)
    }

    /// having($filter)
    pub fn having(mut self, predicate: &str, params: Vec<PhpValue>) -> Result<Self, String> {
        if self.clause == "WHERE" {
            return Err("LogicException: Cannot call having() when clause is set to WHERE".into());
        }
        if !predicate.is_empty() {
            self.predicates.push((predicate.into(), params));
        }
        Ok(self)
    }

    /// conditionSQL(): `(a) OR (b)`, None for an empty group
    pub fn condition_sql(&self) -> Option<(String, Vec<PhpValue>)> {
        if self.predicates.is_empty() {
            return None;
        }
        let sql = self.predicates.iter().map(|(p, _)| format!("({p})")).collect::<Vec<_>>().join(&format!(" {} ", self.connective));
        Some((sql, self.predicates.iter().flat_map(|(_, v)| v.clone()).collect()))
    }
}

