//! SilverStripe\ORM\Queries\SQLConditionalExpression: FROM tables and joins plus WHERE predicates
//! shared by SQLUpdate and SQLDelete (the select side lives in sql_select.rs).

use std::rc::Rc;
use std::sync::OnceLock;

use regex::Regex;

use super::sql_condition_group::SQLConditionGroup;
use super::sql_expression::SQLExpression;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// One `$this->from` value: a table (or raw join) string, or an addJoin() array
#[derive(Clone, Debug, PartialEq)]
pub enum FromItem {
    /// A table name or a raw join string.
    Table(String),
    /// An addJoin() array: `['type' => …, 'table' => …, 'filter' => […], 'order' => …, 'parameters' => […]]`
    Join {
        /// `type`: LEFT, INNER, RIGHT …
        type_: String,
        /// `table`: the joined table (or subquery)
        table: String,
        /// `filter`: the ON predicates
        filter: Vec<String>,
        /// `order`: the position of the join (lower first)
        order: i32,
        /// `parameters`: the parameters of the table / filter
        parameters: Vec<PhpValue>,
    },
}

/// A value given to addWhere(): a plain PHP value or an SQLConditionGroup object
#[derive(Clone, Debug)]
pub enum PredicateValue {
    /// A plain PHP value.
    Value(PhpValue),
    /// An SQLConditionGroup object.
    Group(Rc<dyn SQLConditionGroup>),
}

impl From<PhpValue> for PredicateValue {
    fn from(v: PhpValue) -> Self {
        PredicateValue::Value(v)
    }
}

/// One normalised `$this->where` entry: `[$predicate => $parameters]` or a condition group
#[derive(Clone, Debug)]
pub enum WhereCondition {
    /// A predicate and its parameters.
    Predicate(String, Vec<PhpValue>),
    /// A condition group (its SQL is built when the query is).
    Group(Rc<dyn SQLConditionGroup>),
}

/// addWhere() argument: `$predicate` (string), `[$predicate => $value]` pairs, …
pub type Predicates = Vec<(Key, PredicateValue)>;

/// `['"Col" = ?' => $value]` / `['"Col"' => $value]`
pub fn pred(key: &str, value: PhpValue) -> (Key, PredicateValue) {
    (Key::Str(key.into()), PredicateValue::Value(value))
}

/// A raw SQL predicate without parameters (`addWhere("...")`)
pub fn raw(sql: &str) -> Predicates {
    vec![(Key::Int(0), PredicateValue::Value(PhpValue::Str(sql.into())))]
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/// SQLConditionalExpression::getJoinRegex()
pub fn join_regex() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?is)JOIN\s+.*?\s+(AS|ON|USING\(?)\s+")
}

fn key_is_numeric(k: &Key) -> bool {
    match k {
        Key::Int(_) => true,
        Key::Str(s) => crate::view::field_type::is_numeric(s),
    }
}

fn key_is_empty(k: &Key) -> bool {
    match k {
        Key::Int(i) => *i == 0,
        Key::Str(s) => s.is_empty() || s == "0",
    }
}

/// `$array[$key] = $value` on an ordered PHP array
fn array_set<V>(arr: &mut Vec<(Key, V)>, key: Key, value: V) {
    if let Some(slot) = arr.iter_mut().find(|(k, _)| *k == key) {
        slot.1 = value;
    } else {
        arr.push((key, value));
    }
}

/// `array_merge($a, $b)`: string keys overwrite in place, integer keys are appended and renumbered
pub fn array_merge<V>(a: &mut Vec<(Key, V)>, b: Vec<(Key, V)>) {
    let mut next = 0;
    let old = std::mem::take(a);
    for (k, v) in old.into_iter().chain(b) {
        match k {
            Key::Int(_) => {
                a.push((Key::Int(next), v));
                next += 1;
            }
            Key::Str(_) => array_set(a, k, v),
        }
    }
}

/// `SilverStripe\ORM\Queries\SQLConditionalExpression`: the FROM and WHERE of a query.
#[derive(Clone, Debug)]
pub struct SQLConditionalExpression {
    /// The text replacements (the SQLExpression base).
    pub expression: SQLExpression,
    /// `$where`: the normalised conditions.
    pub where_: Vec<WhereCondition>,
    /// `$connective`: AND or OR between the conditions.
    pub connective: String,
    /// `$from`: alias => table or join, in order.
    pub from: Vec<(Key, FromItem)>,
}

impl Default for SQLConditionalExpression {
    fn default() -> Self {
        SQLConditionalExpression { expression: SQLExpression::default(), where_: vec![], connective: "AND".into(), from: vec![] }
    }
}

impl SQLConditionalExpression {
    /// __construct($from = [], $where = [])
    pub fn new(from: Vec<(Key, FromItem)>, where_: Predicates) -> Result<Self, String> {
        let mut q = SQLConditionalExpression::default();
        q.set_from(from);
        q.set_where(where_)?;
        Ok(q)
    }

    /// setFrom($from) with an array
    pub fn set_from(&mut self, from: Vec<(Key, FromItem)>) -> &mut Self {
        self.from.clear();
        self.add_from(from)
    }

    /// setFrom($from) with a string
    pub fn set_from_str(&mut self, from: &str) -> &mut Self {
        self.from.clear();
        self.add_from_str(from)
    }

    /// addFrom($from) with an array
    pub fn add_from(&mut self, from: Vec<(Key, FromItem)>) -> &mut Self {
        array_merge(&mut self.from, from);
        self
    }

    /// addFrom($from) with a string: a single word is keyed by its unquoted name
    pub fn add_from_str(&mut self, from: &str) -> &mut Self {
        static R: OnceLock<Regex> = OnceLock::new();
        if from.is_empty() || from == "0" {
            return self;
        }
        if re(&R, r"^\s*[^\s]+\s*$").is_match(from) {
            array_set(&mut self.from, Key::Str(from.replace(['"', '`'], "")), FromItem::Table(from.into()));
        } else {
            let next = self.from.iter().filter_map(|(k, _)| if let Key::Int(i) = k { Some(*i + 1) } else { None }).max().unwrap_or(0);
            self.from.push((Key::Int(next), FromItem::Table(from.into())));
        }
        self
    }

    /// setConnective()
    pub fn set_connective(&mut self, value: &str) {
        self.connective = value.into();
    }

    /// getConnective()
    pub fn get_connective(&self) -> &str {
        &self.connective
    }

    /// useDisjunction()
    pub fn use_disjunction(&mut self) {
        self.set_connective("OR");
    }

    /// useConjunction()
    pub fn use_conjunction(&mut self) {
        self.set_connective("AND");
    }

    /// addLeftJoin()
    pub fn add_left_join(&mut self, table: &str, on: &str, alias: &str, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.add_join(table, "LEFT", on, alias, order, parameters)
    }

    /// addRightJoin()
    pub fn add_right_join(&mut self, table: &str, on: &str, alias: &str, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.add_join(table, "RIGHT", on, alias, order, parameters)
    }

    /// addInnerJoin()
    pub fn add_inner_join(&mut self, table: &str, on: &str, alias: &str, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        self.add_join(table, "INNER", on, alias, order, parameters)
    }

    fn add_join(&mut self, table: &str, type_: &str, on: &str, alias: &str, order: i32, parameters: Vec<PhpValue>) -> &mut Self {
        let alias = if alias.is_empty() || alias == "0" { table } else { alias };
        let item = FromItem::Join { type_: type_.into(), table: table.into(), filter: vec![on.into()], order, parameters };
        array_set(&mut self.from, Key::Str(alias.into()), item);
        self
    }

    /// addFilterToJoin()
    pub fn add_filter_to_join(&mut self, table: &str, filter: &str) -> &mut Self {
        if let Some((_, FromItem::Join { filter: f, .. })) = self.from.iter_mut().find(|(k, _)| *k == Key::Str(table.into())) {
            f.push(filter.into());
        }
        self
    }

    /// setJoinFilter()
    pub fn set_join_filter(&mut self, table: &str, filter: &str) -> &mut Self {
        if let Some((_, FromItem::Join { filter: f, .. })) = self.from.iter_mut().find(|(k, _)| *k == Key::Str(table.into())) {
            *f = vec![filter.into()];
        }
        self
    }

    /// isJoinedTo()
    pub fn is_joined_to(&self, alias: &str) -> bool {
        self.from.iter().any(|(k, _)| *k == Key::Str(alias.into()))
    }

    /// queriedTables()
    pub fn queried_tables(&self) -> Vec<String> {
        static Q: OnceLock<Regex> = OnceLock::new();
        let mut tables = vec![];
        for (_, clause) in &self.from {
            let mut table = match clause {
                FromItem::Join { table, .. } => format!("\"{table}\""),
                FromItem::Table(s) => match join_regex().captures(s) {
                    Some(c) => c[1].to_string(),
                    None => s.clone(),
                },
            };
            if !self.expression.replacements_old.is_empty() {
                table = self.expression.apply_replacements(&table);
            }
            tables.push(re(&Q, r#"^"|"$"#).replace_all(&table, "").into_owned());
        }
        tables
    }

    /// getFrom()
    pub fn get_from(&self) -> &Vec<(Key, FromItem)> {
        &self.from
    }

    /// getJoins(&$parameters): every FROM entry as SQL text, in join order
    pub fn get_joins(&self, parameters: &mut Vec<PhpValue>) -> Vec<(Key, String)> {
        static SEL: OnceLock<Regex> = OnceLock::new();
        parameters.clear();
        let mut out = vec![];
        for (alias, join) in self.get_ordered_joins(self.from.clone()) {
            match join {
                FromItem::Table(s) => {
                    if key_is_empty(&alias) || key_is_numeric(&alias) {
                        out.push((alias, s));
                        continue;
                    }
                    let Key::Str(a) = &alias else { unreachable!() };
                    let trimmed = a.trim_matches('"').to_string();
                    let text = if trimmed != s.trim_matches('"') { format!("{s} AS \"{trimmed}\"") } else { s };
                    out.push((alias, text));
                }
                FromItem::Join { type_, table, filter, parameters: p, .. } => {
                    let filter = if filter.len() == 1 { filter[0].clone() } else { format!("({})", filter.join(") AND (")) };
                    let table_sql = if re(&SEL, r"(?i)\bSELECT\b").is_match(&table) { table.clone() } else { format!("\"{table}\"") };
                    let alias_str = match &alias {
                        Key::Str(s) => s.clone(),
                        Key::Int(i) => i.to_string(),
                    };
                    let alias_clause = if alias_str != table { format!(" AS \"{alias_str}\"") } else { String::new() };
                    out.push((alias, format!("{} JOIN {table_sql}{alias_clause} ON {filter}", type_.to_uppercase())));
                    parameters.extend(p);
                }
            }
        }
        out
    }

    /// getOrderedJoins($from): plain tables first, then the joins sorted (stably) by order
    pub fn get_ordered_joins(&self, mut from: Vec<(Key, FromItem)>) -> Vec<(Key, FromItem)> {
        if from.len() <= 1 {
            return from;
        }
        let mut regular = vec![];
        from.retain(|(k, v)| match v {
            FromItem::Table(s) if !join_regex().is_match(s) => {
                regular.push((k.clone(), v.clone()));
                false
            }
            _ => true,
        });
        Self::mergesort(&mut from, &|a: &FromItem, b: &FromItem| match (a, b) {
            (FromItem::Join { order: x, .. }, FromItem::Join { order: y, .. }) if x != y => {
                if x < y {
                    -1
                } else {
                    1
                }
            }
            _ => 0,
        });
        let mut out = regular;
        out.extend(from);
        out
    }

    /// mergesort(&$array, $cmpFunction): a stable merge sort keeping keys
    pub fn mergesort<V: Clone>(array: &mut Vec<(Key, V)>, cmp: &dyn Fn(&V, &V) -> i32) {
        if array.len() < 2 {
            return;
        }
        let halfway = array.len() / 2;
        let mut a1 = array[..halfway].to_vec();
        let mut a2 = array[halfway..].to_vec();
        Self::mergesort(&mut a1, cmp);
        Self::mergesort(&mut a2, cmp);
        if cmp(&a1.last().unwrap().1, &a2[0].1) < 1 {
            a1.extend(a2);
            *array = a1;
            return;
        }
        let mut out = Vec::with_capacity(array.len());
        let (mut i, mut j) = (0, 0);
        while i < a1.len() && j < a2.len() {
            if cmp(&a1[i].1, &a2[j].1) < 1 {
                out.push(a1[i].clone());
                i += 1;
            } else {
                out.push(a2[j].clone());
                j += 1;
            }
        }
        out.extend_from_slice(&a1[i..]);
        out.extend_from_slice(&a2[j..]);
        *array = out;
    }

    /// setWhere($where)
    pub fn set_where(&mut self, where_: Predicates) -> Result<&mut Self, String> {
        self.where_.clear();
        self.add_where(where_)
    }

    /// addWhere($where)
    pub fn add_where(&mut self, where_: Predicates) -> Result<&mut Self, String> {
        let mut normalised = Self::normalise_predicates(where_)?;
        self.where_.append(&mut normalised);
        Ok(self)
    }

    /// setWhereAny($filters)
    pub fn set_where_any(&mut self, filters: Predicates) -> Result<&mut Self, String> {
        self.set_where(vec![])?;
        self.add_where_any(filters)
    }

    /// addWhereAny($filters): the filters joined with OR as one predicate
    pub fn add_where_any(&mut self, filters: Predicates) -> Result<&mut Self, String> {
        let filters = Self::normalise_predicates(filters)?;
        let (predicates, parameters) = Self::split_query_parameters(&filters);
        let clause = format!("({})", predicates.join(") OR ("));
        self.where_.push(WhereCondition::Predicate(clause, parameters));
        Ok(self)
    }

    /// getWhere()
    pub fn get_where(&self) -> &Vec<WhereCondition> {
        &self.where_
    }

    /// getWhereParameterised(&$parameters)
    pub fn get_where_parameterised(&self, parameters: &mut Vec<PhpValue>) -> Vec<String> {
        let (predicates, params) = Self::split_query_parameters(&self.where_);
        *parameters = params;
        predicates
    }

    /// parsePredicate($key, $value)
    fn parse_predicate(key: &Key, value: &PredicateValue) -> Result<WhereCondition, String> {
        let value = match value {
            PredicateValue::Group(g) => return Ok(WhereCondition::Group(g.clone())),
            PredicateValue::Value(v) => v,
        };
        match key {
            Key::Str(k) => {
                let parameters = match value {
                    PhpValue::Array(items) if value.get("type").is_none() => items.iter().map(|(_, v)| v.clone()).collect(),
                    _ => vec![value.clone()],
                };
                let mut k = k.clone();
                if !k.contains('?') {
                    if parameters.len() == 1 {
                        k.push_str(" = ?");
                    } else if parameters.len() > 1 {
                        return Err(format!("Incorrect number of '?' in predicate {k}. Expected {} but none given.", parameters.len()));
                    }
                }
                Ok(WhereCondition::Predicate(k, parameters))
            }
            Key::Int(_) => match value {
                PhpValue::Array(items) => {
                    if items.len() != 1 {
                        return Err("Nested predicates should be given as a single item array in array($predicate => array($parameters)) format)".into());
                    }
                    let (k, v) = &items[0];
                    Self::parse_predicate(k, &PredicateValue::Value(v.clone()))
                }
                v => Ok(WhereCondition::Predicate(v.to_php_string(), vec![])),
            },
        }
    }

    /// normalisePredicates(): skip empty conditions, parse the rest
    fn normalise_predicates(predicates: Predicates) -> Result<Vec<WhereCondition>, String> {
        let mut out = vec![];
        for (key, value) in &predicates {
            let empty_value = matches!(value, PredicateValue::Value(v) if v.is_empty());
            if empty_value && (key_is_empty(key) || key_is_numeric(key)) {
                continue;
            }
            out.push(Self::parse_predicate(key, value)?);
        }
        Ok(out)
    }

    /// splitQueryParameters($conditions, &$predicates, &$parameters)
    pub fn split_query_parameters(conditions: &[WhereCondition]) -> (Vec<String>, Vec<PhpValue>) {
        let mut predicates = vec![];
        let mut parameters = vec![];
        for condition in conditions {
            match condition {
                WhereCondition::Group(g) => {
                    let mut p = vec![];
                    let sql = g.condition_sql(&mut p);
                    if !sql.is_empty() {
                        predicates.push(sql);
                        parameters.extend(p);
                    }
                }
                WhereCondition::Predicate(k, v) => {
                    predicates.push(k.clone());
                    parameters.extend(v.iter().cloned());
                }
            }
        }
        (predicates, parameters)
    }

    /// filtersOnID()
    pub fn filters_on_id(&self) -> bool {
        static R: OnceLock<Regex> = OnceLock::new();
        let mut p = vec![];
        self.get_where_parameterised(&mut p).iter().any(|w| re(&R, r#"^(.*\.)?("|`)?ID("|`)?\s?(=|IN)"#).is_match(w))
    }

    /// filtersOnFK()
    pub fn filters_on_fk(&self) -> bool {
        static R: OnceLock<Regex> = OnceLock::new();
        let mut p = vec![];
        self.get_where_parameterised(&mut p).iter().any(|w| re(&R, r#"^(.*\.)?("|`)?[a-zA-Z]+ID("|`)?\s?(=|IN)"#).is_match(w))
    }

    /// isEmpty()
    pub fn is_empty(&self) -> bool {
        self.from.is_empty()
    }

    /// toSelect()->count(): `SELECT count(*) AS "Count"` over the same FROM and WHERE
    pub fn select_count(&self, ds: &DataStore) -> Result<i64, String> {
        use crate::orm::connect::db_query_builder::DBQueryBuilder;
        let mut params = vec![];
        let mut sql = "SELECT count(*) AS \"Count\"".to_string();
        sql.push_str(&DBQueryBuilder::build_from_fragment(self, &mut params)?);
        sql.push_str(&DBQueryBuilder::build_where_fragment(self, &mut params));
        if !self.expression.replacements_old.is_empty() {
            sql = self.expression.apply_replacements(&sql);
        }
        let rows = ds.prepared(&sql, &params)?;
        Ok(rows.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicates_and_joins() {
        let mut q = SQLConditionalExpression::default();
        q.set_from_str("\"SiteTree\"");
        q.add_left_join("Page", "\"Page\".\"ID\" = \"SiteTree\".\"ID\"", "", 20, vec![]);
        q.add_inner_join("Member", "\"Member\".\"ID\" = 1", "M", 10, vec![PhpValue::Int(3)]);
        let mut p = vec![];
        let joins: Vec<String> = q.get_joins(&mut p).into_iter().map(|(_, s)| s).collect();
        assert_eq!(
            joins,
            vec![
                "\"SiteTree\"".to_string(),
                "INNER JOIN \"Member\" AS \"M\" ON \"Member\".\"ID\" = 1".into(),
                "LEFT JOIN \"Page\" ON \"Page\".\"ID\" = \"SiteTree\".\"ID\"".into()
            ]
        );
        assert_eq!(p, vec![PhpValue::Int(3)]);
        assert_eq!(q.queried_tables(), vec!["SiteTree", "Page", "Member"]);
        q.add_where(vec![pred("\"ID\"", PhpValue::Int(5)), pred("\"A\" IN (?, ?)", PhpValue::list(vec![PhpValue::Int(1), PhpValue::Int(2)]))]).unwrap();
        q.add_where(raw("\"B\" IS NULL")).unwrap();
        q.add_where(vec![(Key::Int(0), PredicateValue::Value(PhpValue::Str(String::new())))]).unwrap();
        let mut p = vec![];
        assert_eq!(q.get_where_parameterised(&mut p), vec!["\"ID\" = ?", "\"A\" IN (?, ?)", "\"B\" IS NULL"]);
        assert_eq!(p.len(), 3);
        assert!(q.filters_on_id());
        assert!(q.add_where(vec![pred("\"X\"", PhpValue::list(vec![PhpValue::Int(1), PhpValue::Int(2)]))]).is_err());
    }
}
