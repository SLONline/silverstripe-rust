//! SilverStripe\ORM\DataList: a list of records of a class over its DataQuery (filter(), exclude(),
//! sort(), limit() and the other query methods change the query through alterDataQuery()), the
//! hydration of the rows into DataObjects (RecordClassName → class) and eager loading.

use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
pub use crate::orm::data_query::DataQuerySubGroup;
use crate::orm::data_query::DataQuery;
use crate::orm::filters::search_filter::{create_search_filter, Clause};
use crate::orm::queries::sql_select::SQLSelect;
use crate::orm::{DataStore, Stage};
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\DataList`: a lazy query for records of one class over its DataQuery; it runs
/// only when its items, count or columns are read
#[derive(Clone, Debug)]
pub struct DataList {
    /// protected DataQuery $dataQuery
    data_query: DataQuery,
    /// `$eagerLoadRelationChains`: the longest chains to load
    eager_load_relation_chains: Vec<String>,
    /// `$eagerLoadAllRelations`: every chain and its part chains, with the callback that filters it
    eager_load_all_relations: Vec<(String, Option<EagerLoadCallback>)>,
}

/// an eagerLoad() callback: `fn (DataList $list): DataList`
#[derive(Clone)]
pub struct EagerLoadCallback(pub std::rc::Rc<dyn Fn(DataList) -> DataList>);

impl std::fmt::Debug for EagerLoadCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EagerLoadCallback")
    }
}

/// A DataList method that is alterDataQuery() with the DataQuery method of the same name
macro_rules! alter {
    ($(#[$m:meta])* $name:ident($($a:ident: $t:ty),*)) => {
        $(#[$m])*
        pub fn $name(self, $($a: $t),*) -> DataList {
            self.alter_data_query(|q| {
                q.$name($($a),*);
            })
        }
    };
}

/// A DataList method that is the DataQuery method of the same name on its query
macro_rules! query {
    ($(#[$m:meta])* $name:ident($($a:ident: $t:ty),*) -> $r:ty) => {
        $(#[$m])*
        pub fn $name(&self, $($a: $t),*) -> $r {
            self.data_query.$name($($a),*)
        }
    };
}

impl DataList {
    /// DataList::create($class) / Class::get()
    pub fn create(class: &str) -> DataList {
        DataList::from_query(DataQuery::create(class))
    }

    /// a list over a DataQuery (setDataQuery())
    pub fn from_query(data_query: DataQuery) -> DataList {
        DataList { data_query, eager_load_relation_chains: vec![], eager_load_all_relations: vec![] }
    }

    /// dataQuery(): the list's query
    pub fn data_query(&self) -> &DataQuery {
        &self.data_query
    }

    /// setDataQuery($dataQuery): a list with the query replaced
    pub fn set_data_query(mut self, data_query: DataQuery) -> DataList {
        self.data_query = data_query;
        self
    }

    /// alterDataQuery($callback): a list whose query the callback changed
    pub fn alter_data_query(mut self, callback: impl FnOnce(&mut DataQuery)) -> DataList {
        callback(&mut self.data_query);
        self
    }

    /// alterDataQuery($callback) with a callback that can fail
    pub fn try_alter_data_query<E>(mut self, callback: impl FnOnce(&mut DataQuery) -> Result<(), E>) -> Result<DataList, E> {
        callback(&mut self.data_query)?;
        Ok(self)
    }

    /// DataList::reset($class = ''): DataQuery::reset() of the class
    pub fn reset(class: &str) {
        DataQuery::reset(class);
    }

    /// DataList::resetAndDestroyCache(): every cached query dropped (PHP also calls destroy() on the
    /// cached records to free them; dropping the cache frees them here)
    pub fn reset_and_destroy_cache() {
        Self::reset("");
    }

    alter!(
        /// DataQuery::initialiseQuery(): the `default_sort` config of the class when the list has no sort
        with_default_sort()
    );
    alter!(
        /// sort(null): no ORDER BY
        without_sort()
    );
    alter!(
        /// sort('Field', 'ASC'|'DESC'): replaces the default sort, further calls add columns
        sort(field: &str, dir: &str)
    );
    alter!(
        /// DataQuery::with($name, $query, $cteFields, $recursive)
        with_query(name: &str, query: DataQuery, cte_fields: &[&str], recursive: bool)
    );
    alter!(
        /// orderBy($orderBy): a raw ORDER BY
        order_by(order_by: &str)
    );
    alter!(
        /// reverse(): DataQuery::reverseSort()
        reverse()
    );
    alter!(
        /// limit($length, $offset)
        limit_offset(length: Option<usize>, offset: usize)
    );
    alter!(
        /// distinct($value)
        distinct(value: bool)
    );
    alter!(
        /// limit($length)
        limit(n: usize)
    );
    alter!(
        /// Versioned::get_by_stage() / updateListToAlsoIncludeStage(): read the given stage
        in_stage(stage: Stage)
    );
    alter!(
        /// setDataQueryParam($key, $value)
        set_data_query_param(key: &str, value: &str)
    );
    alter!(
        /// DataQuery::selectFromTable($table, $fields)
        select_from_table(table: &str, fields: &[String])
    );
    alter!(
        /// DataQuery::addSelectFromTable($table, $fields)
        add_select_from_table(table: &str, fields: &[String])
    );
    alter!(
        /// DataQuery::selectField($fieldExpression, $alias)
        select_field(field_expression: &str, alias: Option<&str>)
    );
    alter!(
        /// DataQuery::setAllowCollidingFieldStatements($value)
        set_allow_colliding_field_statements(value: bool)
    );
    alter!(
        /// setUseCache($useCache): the query results are cached per data class until DataList::reset()
        set_use_cache(use_cache: bool)
    );
    alter!(
        /// where($predicate)
        where_(predicate: &str, params: Vec<PhpValue>)
    );
    alter!(
        /// leftJoin($table, $onClause, $alias)
        left_join(table: &str, on: &str, alias: Option<&str>)
    );
    alter!(
        /// innerJoin($table, $onClause, $alias)
        inner_join(table: &str, on: &str, alias: Option<&str>)
    );
    alter!(
        /// rightJoin($table, $onClause, $alias)
        right_join(table: &str, on: &str, alias: Option<&str>)
    );
    alter!(
        /// whereAny($filters)
        where_any(predicates: &[(&str, Vec<PhpValue>)])
    );
    alter!(
        /// DataQuery::pushQueryManipulator($manipulator)
        push_query_manipulator(manipulator: std::rc::Rc<dyn crate::orm::data_query_manipulator::DataQueryManipulator>)
    );
    alter!(
        /// DataQuery::having($having)
        having(predicate: &str, params: Vec<PhpValue>)
    );
    alter!(
        /// DataQuery::groupby($groupby)
        group_by(field: &str)
    );
    alter!(
        /// setQueriedColumns($queriedColumns)
        set_queried_columns(columns: Option<Vec<String>>)
    );

    query!(
        /// DataQuery::getQueryParams() in a reading stage
        get_query_params_in(stage: Stage) -> Option<Vec<(String, String)>>
    );
    query!(
        /// DataQuery::getAllowCollidingFieldStatements()
        get_allow_colliding_field_statements() -> bool
    );
    query!(
        /// DataQuery::getCacheKey()
        get_cache_key(ds: &DataStore) -> Result<String, OrmError>
    );
    query!(
        /// DataQuery::firstRow(), executed
        first_row(ds: &DataStore) -> Result<Option<crate::orm::data_object::Record>, OrmError>
    );
    query!(
        /// DataQuery::lastRow(), executed
        last_row(ds: &DataStore) -> Result<Option<crate::orm::data_object::Record>, OrmError>
    );
    query!(
        /// SearchFilter::getDbName() of a field of the list's class
        db_name(field: &str) -> String
    );
    query!(
        /// DataQuery::expressionForField($field)
        expression_for_field(field: &str, stage: Stage) -> Result<Option<String>, OrmError>
    );
    query!(
        /// DataQuery::aggregate($expression)
        aggregate(ds: &DataStore, expression: &str) -> Result<PhpValue, OrmError>
    );
    query!(
        /// max($fieldName)
        max(ds: &DataStore, field: &str) -> Result<PhpValue, OrmError>
    );
    query!(
        /// min($fieldName)
        min(ds: &DataStore, field: &str) -> Result<PhpValue, OrmError>
    );
    query!(
        /// avg($fieldName)
        avg(ds: &DataStore, field: &str) -> Result<PhpValue, OrmError>
    );
    query!(
        /// sum($fieldName)
        sum(ds: &DataStore, field: &str) -> Result<PhpValue, OrmError>
    );
    query!(
        /// exists()
        exists(ds: &DataStore) -> Result<bool, OrmError>
    );
    query!(
        /// count()
        count(ds: &DataStore) -> Result<i64, OrmError>
    );
    query!(
        /// DataQuery::column('ID')
        ids(ds: &DataStore) -> Result<Vec<i64>, OrmError>
    );
    query!(
        /// SQLSelect::isJoinedTo($alias)
        is_joined_to(alias: &str) -> bool
    );
    query!(
        /// the tables of the finalised query in a reading stage
        finalised_tables_in(stage: Stage) -> Vec<String>
    );
    query!(
        /// the tables queried
        queried_tables() -> Vec<String>
    );
    query!(
        /// the tables queried in a reading stage
        queried_tables_in(stage: Stage) -> Vec<String>
    );
    query!(
        /// the limit of the query: (length, offset)
        get_limit() -> (Option<usize>, usize)
    );
    query!(
        /// the joins of the query (type, table, alias, on) in a reading stage
        join_specs(stage: Stage) -> Vec<(String, String, String, String)>
    );

    /// DataQuery::getFinalisedQuery($queriedColumns) of the list (`select`: one column selected as `_`)
    pub fn get_finalised_query(&self, select: Option<&str>, stage: Stage) -> Result<SQLSelect, OrmError> {
        self.data_query.get_finalised_query(select, stage)
    }

    /// DataQuery::getQueryParam($key)
    pub fn get_query_param(&self, key: &str) -> Option<&str> {
        self.data_query.get_query_param(key)
    }

    /// DataQuery::getQueryParams()
    pub fn query_params(&self) -> &[(String, String)] {
        self.data_query.query_params()
    }

    /// DataQuery::having() clauses and groupby() fields
    pub fn having_and_group_by(&self) -> (&[(String, Vec<PhpValue>)], &[String]) {
        self.data_query.having_and_group_by()
    }

    /// DataQuery::with($name, DataList $list->dataQuery(), $cteFields, $recursive)
    pub fn with(self, name: &str, query: DataList, cte_fields: &[&str], recursive: bool) -> DataList {
        self.with_query(name, query.data_query, cte_fields, recursive)
    }

    /// DataQuery::removeFilterOn($fieldExpression)
    pub fn remove_filter_on(self, field_expression: &str) -> Result<DataList, String> {
        self.try_alter_data_query(|q| q.remove_filter_on(field_expression).map(|_| ()))
    }

    /// DataQuery::union($list->dataQuery(), $type)
    pub fn union(self, list: &DataList, kind: Option<&str>) -> Result<DataList, String> {
        self.try_alter_data_query(|q| q.union(&list.data_query, kind).map(|_| ()))
    }

    /// DataQuery::disjunctiveGroup($clause) / conjunctiveGroup($clause) with `connective`
    pub fn sub_group_with(self, connective: &str, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<DataList, String> {
        self.try_alter_data_query(|q| q.sub_group_with(connective, clause, build).map(|_| ()))
    }

    /// DataQuery::disjunctiveGroup(): a group of predicates joined by OR, added as one
    /// `WHERE` (or `HAVING` when `clause` is "HAVING") condition
    pub fn disjunctive_group(self, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<DataList, String> {
        self.sub_group_with("OR", clause, build)
    }

    /// DataQuery::conjunctiveGroup(): a group of predicates joined by AND, added as one
    /// `WHERE` (or `HAVING` when `clause` is "HAVING") condition
    pub fn conjunctive_group(self, clause: &str, build: impl FnOnce(DataQuerySubGroup) -> Result<DataQuerySubGroup, String>) -> Result<DataList, String> {
        self.sub_group_with("AND", clause, build)
    }

    /// DataList::applyRelation($field, &$columnName, $linearOnly)
    pub fn apply_relation_field(&mut self, field: &str, linear_only: bool) -> Result<String, String> {
        self.data_query.apply_relation_field(field, linear_only)
    }

    /// DataQuery::applyRelation($relation, $linearOnly)
    pub fn apply_relation(&mut self, relation: &[String], linear_only: bool) -> Result<String, String> {
        self.data_query.apply_relation(relation, linear_only)
    }

    /// DataQuery::applyRelationPrefix($relation)
    pub fn apply_relation_prefix(relation: &[String]) -> String {
        DataQuery::apply_relation_prefix(relation)
    }

    /// DataList::filterOrExcludeByList(): the list must be of the same class hierarchy when both columns
    /// are ID, then DataQuery::filterByQuery() / excludeByQuery()
    fn filter_or_exclude_by_list(self, list: &DataList, field_to_filter_by: &str, field_from_other_list: &str, exclude: bool) -> Result<DataList, String> {
        let is_a = |a: &str, b: &str| DataObjectSchema::ancestry(a).iter().any(|c| c == b);
        let (class, other) = (self.data_class().to_string(), list.data_class().to_string());
        if field_to_filter_by == "ID" && field_from_other_list == "ID" && !is_a(&class, &other) && !is_a(&other, &class) {
            return Err("InvalidArgumentException: If both columns are ID, the $list dataclass must be in the same class hierarchy as the dataclass in this list".into());
        }
        self.try_alter_data_query(|q| q.filter_or_exclude_by_query(&list.data_query, field_to_filter_by, field_from_other_list, exclude).map(|_| ()))
    }

    /// DataList::dataClass()
    pub fn data_class(&self) -> &str {
        &self.data_query.class
    }

    /// filter('Field' | 'Field:not', $value) – ExactMatchFilter
    pub fn filter(self, field: &str, value: PhpValue) -> DataList {
        let (field, modifier) = field.split_once(':').unwrap_or((field, ""));
        let negate = modifier.eq_ignore_ascii_case("not");
        self.alter_data_query(|q| {
            q.where_exact(field, value, negate);
        })
    }

    /// filter('Field', [$a, $b]) – ExactMatchFilter::manyFilter (`IN (…)`)
    pub fn filter_any(self, field: &str, values: Vec<PhpValue>) -> DataList {
        self.alter_data_query(|q| {
            q.where_in(field, values);
        })
    }

    /// DataList::filter([$expression => $value, …]) (addFilter()): a SearchFilter per expression
    /// (`Field[:Filter[:modifier…]]`, relations and aggregates included), each applied to the query
    pub fn filter_by(self, filters: &[(&str, PhpValue)]) -> Result<DataList, String> {
        let mut list = self;
        for (expression, value) in filters {
            let filter = create_search_filter(expression, value.clone())?;
            list = filter.apply_to(list, true)?;
        }
        Ok(list)
    }

    /// DataList::filterAny([$expression => $value, …]): the filters in a disjunctive group (a HAVING group
    /// when an expression is an aggregate, getFilterAnySubquery())
    pub fn filter_any_by(self, filters: &[(&str, PhpValue)]) -> Result<DataList, String> {
        let having = filters.iter().any(|(f, _)| {
            let upper = f.to_uppercase();
            ["COUNT", "SUM", "AVG", "MIN", "MAX"].iter().any(|a| upper.contains(&format!(".{a}(")))
        });
        self.sub_group(filters, true, if having { "HAVING" } else { "WHERE" })
    }

    /// DataList::exclude([$expression => $value, …]): every filter's exclude() in a disjunctive group
    /// (excludes the records matching all the filters)
    pub fn exclude_by(self, filters: &[(&str, PhpValue)]) -> Result<DataList, String> {
        self.sub_group(filters, false, "WHERE")
    }

    /// DataList::excludeAny([$expression => $value, …]): each filter's exclude() on the query
    pub fn exclude_any_by(self, filters: &[(&str, PhpValue)]) -> Result<DataList, String> {
        let mut list = self;
        for (expression, value) in filters {
            let filter = create_search_filter(expression, value.clone())?;
            list = filter.apply_to(list, false)?;
        }
        Ok(list)
    }

    /// DataQuery::disjunctiveGroup($clause) (DataQuery_SubGroup): the filters' clauses joined with OR,
    /// added as one WHERE (or HAVING) predicate; their joins and GROUP BY go to the query
    fn sub_group(self, filters: &[(&str, PhpValue)], inclusive: bool, clause: &str) -> Result<DataList, String> {
        let mut list = self;
        let mut predicates: Vec<String> = vec![];
        let mut params: Vec<PhpValue> = vec![];
        let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(&list.data_query.class));
        for (expression, value) in filters {
            let filter = create_search_filter(expression, value.clone())?;
            match filter.clause(&mut list, inclusive)? {
                Clause::Where(p, v) => {
                    if clause == "HAVING" {
                        return Err("LogicException: Cannot call where() when clause is set to HAVING".into());
                    }
                    if !p.is_empty() {
                        predicates.push(p);
                        params.extend(v);
                    }
                }
                Clause::Having(p, v) => {
                    if clause == "WHERE" {
                        return Err("LogicException: Cannot call having() when clause is set to WHERE".into());
                    }
                    predicates.push(p);
                    params.extend(v);
                    // applyAggregate(): groupby() on the subgroup is the query's
                    list.data_query.group_by.push(format!("\"{base}\".\"ID\""));
                }
            }
        }
        if predicates.is_empty() {
            return Ok(list);
        }
        // conditionSQL(): buildWhereFragment() without the keyword
        let predicate = format!("({})", predicates.join(") OR ("));
        Ok(if clause == "HAVING" { list.having(&predicate, params) } else { list.where_(&predicate, params) })
    }

    /// DataList::byIDs()
    pub fn by_ids(self, ids: &[i64]) -> DataList {
        self.filter_any("ID", ids.iter().map(|i| PhpValue::Int(*i)).collect())
    }

    /// exclude('Field', $value)
    pub fn exclude(self, field: &str, value: PhpValue) -> DataList {
        let (field, modifier) = field.split_once(':').unwrap_or((field, ""));
        let negate = !modifier.eq_ignore_ascii_case("not");
        self.alter_data_query(|q| {
            q.where_exact(field, value, negate);
        })
    }

    /// DataList::sort(...$args) with a string (`"Col [DIR], Rel.Col [DIR]"`) or null: the sort is
    /// wiped, every column validated (no raw SQL, linear relations only) and its relation joined
    pub fn sort_string(self, sort: Option<&str>) -> Result<DataList, String> {
        let Some(sort) = sort else { return self.sort_columns(&[]) };
        if sort.is_empty() {
            return Err("InvalidArgumentException: Invalid sort parameter".into());
        }
        let re = regex::Regex::new(r#"(?i)^(.+) ([^"]+)$"#).unwrap();
        let mut cols: Vec<(String, String)> = vec![];
        for col_dir in sort.split(',') {
            let (column, direction) = match re.captures(col_dir.trim()) {
                Some(m) => (m[1].to_string(), m[2].to_string()),
                None => (col_dir.to_string(), "ASC".to_string()),
            };
            // $newSort[$column] = $direction: a repeated column keeps its first position
            match cols.iter_mut().find(|(c, _)| *c == column) {
                Some(e) => e.1 = direction,
                None => cols.push((column, direction)),
            }
        }
        self.sort_columns(&cols)
    }

    /// DataList::sort([$column => $direction, ...]) (and sort($column, $direction))
    pub fn sort_columns(mut self, sort: &[(String, String)]) -> Result<DataList, String> {
        for (column, direction) in sort {
            self.validate_sort_column(column)?;
            let dir = direction.to_lowercase();
            if dir != "asc" && dir != "desc" {
                return Err(format!("InvalidArgumentException: Invalid sort direction {direction}"));
            }
        }
        // Wipe the sort
        self.data_query.raw_order_by = None;
        self.data_query.sort.clear();
        self.data_query.sort_is_default = false;
        for (column, direction) in sort {
            let relation_column = self.apply_relation_field(column, true)?;
            self.data_query.sort.push((relation_column, direction.to_uppercase()));
        }
        Ok(self)
    }

    /// DataList::validateSortColumn()
    fn validate_sort_column(&self, column: &str) -> Result<(), String> {
        let mut col = column.trim().to_string();
        // Strip double quotes from single field names e.g. '"Title"'
        if col.len() > 2 && col.starts_with('"') && col.ends_with('"') && !col[1..col.len() - 1].contains('"') {
            col = col.replace('"', "");
        }
        let column_name = self.clone().apply_relation_field(&col, true)?;
        if col == column_name {
            return Err(format!("InvalidArgumentException: Invalid sort column {column}"));
        }
        Ok(())
    }

    /// prepopulateCaches(): the IDs of the list (unsorted unless a limit decides which records those
    /// are, as on a page of a GridField) handed to the onPrepopulateCaches extensions
    pub fn prepopulate_caches(&self, ds: &DataStore) -> Result<(), OrmError> {
        let list = if self.data_query.limit.is_some() || self.data_query.offset > 0 { self.clone() } else { self.clone().sort_string(None)? };
        let ids: Vec<i64> = list.column(ds, "ID")?.iter().map(PhpValue::to_int).collect();
        let hooks = PREPOPULATE_CACHES_HOOKS.with(|h| h.borrow().clone());
        for hook in hooks {
            hook(ds, &self.data_query.class, &ids)?;
        }
        Ok(())
    }

    /// newObject($initialFields = null): a new record of the data class with the fields set
    pub fn new_object(&self, ds: &DataStore, initial_fields: &[(String, PhpValue)]) -> DataObject {
        let mut o = DataObject::create(ds, &self.data_query.class);
        for (k, v) in initial_fields {
            o.set_field(k, v.clone());
        }
        o
    }

    /// canFilterBy($fieldName): every relation of a `Rel.Rel.Field` path exists and the last model has
    /// the database field
    pub fn can_filter_by(&self, field_name: &str) -> bool {
        let mut parts: Vec<&str> = field_name.split('.').collect();
        let field = parts.pop().unwrap_or("");
        let mut model = self.data_query.class.clone();
        for r in parts {
            let Some(c) = DataObjectSchema::get_relation_class(&model, r) else { return false };
            model = c;
        }
        DataObjectSchema::field_spec(&model, field).is_some()
    }

    /// canSortBy($fieldName) (SQLSelect::canSortBy(): any field name is sortable)
    pub fn can_sort_by(&self, _field_name: &str) -> bool {
        true
    }

    /// DataList::filterByList($list, $fieldToFilterBy, $fieldFromOtherList)
    pub fn filter_by_list(self, list: &DataList, field_to_filter_by: &str, field_from_other_list: &str) -> Result<DataList, String> {
        self.filter_or_exclude_by_list(list, field_to_filter_by, field_from_other_list, false)
    }

    /// DataList::excludeByList($list, $fieldToFilterBy, $fieldFromOtherList)
    pub fn exclude_by_list(self, list: &DataList, field_to_filter_by: &str, field_from_other_list: &str) -> Result<DataList, String> {
        self.filter_or_exclude_by_list(list, field_to_filter_by, field_from_other_list, true)
    }

    /// DataList::subtract($list) (deprecated): excludeByList($list)
    pub fn subtract(self, list: &DataList) -> Result<DataList, String> {
        self.exclude_by_list(list, "ID", "ID")
    }

    /// DataObject::loadLazyFields() of the rows: the fields of a row's class missing from the
    /// query (the subclass tables) read by one query per class (the list's reading mode)
    fn load_lazy_fields(&self, ds: &DataStore, rows: &mut [crate::orm::data_object::Record]) -> Result<(), OrmError> {
        let class_of = |row: &crate::orm::data_object::Record| {
            let get = |k: &str| row.iter().find(|(n, _)| n == k).map(|(_, v)| v.to_php_string()).filter(|v| !v.is_empty());
            get("RecordClassName").or_else(|| get("ClassName")).unwrap_or_else(|| self.data_query.class.clone())
        };
        let mut classes: Vec<String> = vec![];
        for row in rows.iter() {
            let c = class_of(row);
            if !classes.contains(&c) {
                classes.push(c);
            }
        }
        for class in classes {
            if DataObjectSchema::spec(&class).is_none() {
                continue;
            }
            let idx: Vec<usize> = (0..rows.len()).filter(|i| class_of(&rows[*i]) == class).collect();
            let missing: Vec<String> =
                DataObjectSchema::field_specs(&class).into_iter().map(|(f, _)| f).filter(|f| !rows[idx[0]].iter().any(|(k, _)| k == f)).collect();
            if missing.is_empty() {
                continue;
            }
            let ids: Vec<PhpValue> =
                idx.iter().filter_map(|i| rows[*i].iter().find(|(k, _)| k == "ID").map(|(_, v)| v.clone())).filter(|v| v.to_int() > 0).collect();
            let mut loaded: Vec<crate::orm::data_object::Record> = vec![];
            if !ids.is_empty() {
                // a new DataQuery of the class in the list's reading mode, without its sort
                let mut lazy = DataQuery::create(&class);
                lazy.query_params = self.data_query.query_params.clone();
                lazy.stage = self.data_query.stage;
                lazy.without_sort();
                lazy.set_queried_columns(Some(missing.clone()));
                lazy.where_in("ID", ids);
                let (sql, params) = lazy.finalised_sql(None, ds.get_stage())?;
                loaded = ds.prepared(&sql, &params)?;
            }
            for i in idx {
                let id = rows[i].iter().find(|(k, _)| k == "ID").map(|(_, v)| v.to_int()).unwrap_or(0);
                let found = loaded.iter().find(|r| r.iter().any(|(k, v)| k == "ID" && v.to_int() == id));
                for f in &missing {
                    // No data means that the query returned nothing; assign 'null' to all the requested fields
                    let v = found.and_then(|r| r.iter().find(|(k, _)| k == f)).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                    rows[i].push((f.clone(), v));
                }
            }
        }
        Ok(())
    }

    /// getFinalisedQuery() without the eager loading: the rows of the list
    pub fn rows(&self, ds: &DataStore) -> Result<Vec<crate::orm::data_object::Record>, OrmError> {
        let (sql, params) = self.data_query.finalised_sql(None, ds.get_stage())?;
        let mut rows = self.data_query.execute(ds, &sql, &params)?;
        self.load_lazy_fields(ds, &mut rows)?;
        Ok(rows)
    }

    /// iterate the list (getIterator()): the records of the rows, with the eager loaded relations
    pub fn to_vec(&self, ds: &DataStore) -> Result<Vec<DataObject>, OrmError> {
        let rows = self.rows(ds)?;
        let eager = crate::orm::eager_loaded_list::fetch_eager_load_relations(ds, self, &rows)?;
        let params = self.get_query_params_in(ds.get_stage());
        Ok(rows
            .into_iter()
            .map(|row| {
                let mut item = self.create_data_object(row);
                item.set_source_query_params(params.clone());
                // setDataObjectEagerLoadedData()
                let id = item.id();
                for (relation, by_id) in &eager {
                    if let Some((_, d)) = by_id.iter().find(|(i, _)| *i == id) {
                        item.set_eager_loaded_data(relation, d.clone());
                    }
                }
                item
            })
            .collect())
    }

    /// chunkedFetch($chunkSize): the records read in chunks of limit($chunkSize, $chunkSize * $n)
    pub fn chunked_fetch<'a>(&self, ds: &'a DataStore, chunk_size: i64) -> Result<ChunkedFetch<'a>, String> {
        if chunk_size < 1 {
            return Err(format!(
                "InvalidArgumentException: {DATA_LIST_CLASS}::{DATA_LIST_CLASS}::chunkedFetch: chunkSize must be greater than or equal to 1"
            ));
        }
        Ok(ChunkedFetch { list: self.clone(), ds, chunk_size: chunk_size as usize, current_chunk: 0, buffer: Default::default(), done: false })
    }

    /// createDataObject($row): the class of RecordClassName (failover ClassName, then the list's class)
    pub fn create_data_object(&self, mut row: crate::orm::data_object::Record) -> DataObject {
        let get = |row: &crate::orm::data_object::Record, k: &str| row.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        if !get(&row, "ClassName").map(|v| v.truthy()).unwrap_or(false) {
            set_row(&mut row, "ClassName", PhpValue::Str(self.data_query.class.clone()));
        }
        if !get(&row, "RecordClassName").map(|v| v.truthy()).unwrap_or(false) {
            let cn = get(&row, "ClassName").unwrap_or(PhpValue::Null);
            set_row(&mut row, "RecordClassName", cn);
        }
        let record_class = get(&row, "RecordClassName").map(|v| v.to_php_string()).unwrap_or_default();
        // instantiate the RecordClassName class only if it exists, otherwise the list's data class
        let class = if crate::core::class_info::ClassInfo::exists(&record_class) { record_class } else { self.data_query.class.clone() };
        // DataObject::CREATE_HYDRATED with the list's query parameters ($sourceQueryParams)
        let mut o = DataObject::hydrated(&class, row);
        o.set_source_query_params(self.get_query_params_in(self.data_query.stage.unwrap_or(Stage::Draft)));
        o
    }

    /// `$eagerLoadRelationChains`
    pub fn eager_load_relation_chains(&self) -> &[String] {
        &self.eager_load_relation_chains
    }

    /// `$eagerLoadAllRelations[$chain]`
    pub fn eager_load_callback(&self, chain: &str) -> Option<&EagerLoadCallback> {
        self.eager_load_all_relations.iter().find(|(c, _)| c == chain).and_then(|(_, cb)| cb.as_ref())
    }

    /// eagerLoad(...$relationChains): chains like `Parent.Children`, each with an optional callback
    /// filtering the list it loads; at most 3 levels
    pub fn eager_load(&self, relation_chains: &[(&str, Option<EagerLoadCallback>)]) -> Result<DataList, String> {
        let mut list = self.clone();
        for (relation_chain, callback) in relation_chains {
            if list.eager_load_all_relations.iter().any(|(c, _)| c == relation_chain) {
                continue;
            }
            let parts: Vec<&str> = relation_chain.split('.').collect();
            let count = parts.len();
            if count > 3 {
                return Err(format!("InvalidArgumentException: Eager loading only supports up to 3 levels of nesting, passed {count} levels - {relation_chain}"));
            }
            for i in 1..=count {
                let item = parts[..i].join(".");
                list.eager_load_relation_chains.retain(|c| *c != item);
                if !list.eager_load_all_relations.iter().any(|(c, _)| *c == item) {
                    list.eager_load_all_relations.push((item, None));
                }
            }
            if let Some(e) = list.eager_load_all_relations.iter_mut().find(|(c, _)| c == relation_chain) {
                e.1 = callback.clone();
            }
            list.eager_load_relation_chains.push(relation_chain.to_string());
        }
        Ok(list)
    }

    /// DataList::byID()
    pub fn by_id(&self, ds: &DataStore, id: i64) -> Result<Option<DataObject>, OrmError> {
        Ok(self.clone().filter("ID", PhpValue::Int(id)).limit(1).to_vec(ds)?.into_iter().next())
    }

    /// DataList::first(): the first record in the list order, if any
    pub fn first(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        Ok(self.clone().limit(1).to_vec(ds)?.into_iter().next())
    }

    /// DataList::map($key, $value)->toArray(): later keys overwrite earlier ones
    pub fn map(&self, ds: &DataStore, key: &str, value: &str) -> Result<Vec<(String, PhpValue)>, OrmError> {
        let mut out: Vec<(String, PhpValue)> = vec![];
        for o in self.to_vec(ds)? {
            let k = o.get_field(key).to_php_string();
            let v = o.get_field(value);
            match out.iter_mut().find(|(x, _)| *x == k) {
                Some(e) => e.1 = v,
                None => out.push((k, v)),
            }
        }
        Ok(out)
    }

    /// column($colName) (DataQuery::column()): the field and the ORDER BY columns are selected
    /// (ensureSelectContainsOrderbyColumns()); DataList::column() reads it with distinct(false)
    pub fn column(&self, ds: &DataStore, col_name: &str) -> Result<Vec<PhpValue>, OrmError> {
        self.clone().distinct(false).data_query.column(ds, col_name)
    }

    /// columnUnique($colName): distinct(true)->column($colName)
    pub fn column_unique(&self, ds: &DataStore, col_name: &str) -> Result<Vec<PhpValue>, OrmError> {
        self.clone().distinct(true).data_query.column(ds, col_name)
    }

    /// last(): the last record in the list's order
    pub fn last(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        let count = self.count(ds)? as usize;
        let index = (count + self.data_query.offset).saturating_sub(1);
        Ok(self.clone().limit_offset(Some(1), index).to_vec(ds)?.into_iter().next())
    }

    /// find($key, $value): the first record with the field value
    pub fn find(&self, ds: &DataStore, key: &str, value: PhpValue) -> Result<Option<DataObject>, OrmError> {
        self.clone().filter(key, value).first(ds)
    }

    /// filterByCallback($callback): the records the callback accepts (an ArrayList in PHP)
    pub fn filter_by_callback(&self, ds: &DataStore, callback: impl Fn(&DataObject) -> bool) -> Result<Vec<DataObject>, OrmError> {
        Ok(self.to_vec(ds)?.into_iter().filter(|o| callback(o)).collect())
    }

    /// removeAll(): remove() (delete()) every record, unsorted
    pub fn remove_all(&self, ds: &DataStore) -> Result<(), OrmError> {
        for mut item in self.clone().without_sort().to_vec(ds)? {
            item.delete(ds)?;
        }
        Ok(())
    }

    /// removeByFilter($filter): remove() every record matching the WHERE predicate
    pub fn remove_by_filter(&self, ds: &DataStore, predicate: &str, params: Vec<PhpValue>) -> Result<(), OrmError> {
        self.clone().without_sort().where_(predicate, params).remove_all(ds)
    }
}

/// A DataList extension's onPrepopulateCaches($ids): (data class, IDs)
pub type PrepopulateCachesHook = fn(&DataStore, &str, &[i64]) -> Result<(), OrmError>;

thread_local! {
    static PREPOPULATE_CACHES_HOOKS: std::cell::RefCell<Vec<PrepopulateCachesHook>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Register a DataList extension's onPrepopulateCaches() (e.g. Versioned's DataListExtension)
pub fn register_prepopulate_caches_hook(hook: PrepopulateCachesHook) {
    PREPOPULATE_CACHES_HOOKS.with(|h| {
        let mut h = h.borrow_mut();
        if !h.iter().any(|x| *x as usize == hook as usize) {
            h.push(hook);
        }
    });
}

/// `$row[$key] = $value` (a new key goes last)
fn set_row(row: &mut crate::orm::data_object::Record, key: &str, value: PhpValue) {
    match row.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = value,
        None => row.push((key.to_string(), value)),
    }
}

const DATA_LIST_CLASS: &str = "SilverStripe\\ORM\\DataList";

/// The generator of DataList::chunkedFetch()
pub struct ChunkedFetch<'a> {
    list: DataList,
    ds: &'a DataStore,
    chunk_size: usize,
    current_chunk: usize,
    buffer: std::collections::VecDeque<DataObject>,
    done: bool,
}

impl Iterator for ChunkedFetch<'_> {
    type Item = Result<DataObject, OrmError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.buffer.is_empty() && !self.done {
            let chunk = self.list.clone().limit_offset(Some(self.chunk_size), self.chunk_size * self.current_chunk);
            match chunk.to_vec(self.ds) {
                Ok(items) => {
                    // If our last chunk had less item than our chunkSize, we've reach the end.
                    self.done = items.len() < self.chunk_size;
                    self.current_chunk += 1;
                    self.buffer.extend(items);
                }
                Err(e) => {
                    self.done = true;
                    return Some(Err(e));
                }
            }
        }
        self.buffer.pop_front().map(Ok)
    }
}
