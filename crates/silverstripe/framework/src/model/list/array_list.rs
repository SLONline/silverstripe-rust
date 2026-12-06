//! `SilverStripe\Model\List\ArrayList` – an in-memory SS_List of template values (records, ArrayData, scalars).
//!
//! Field values of the items are read like `ArrayList::extractValue()`: the item's field (or method without
//! arguments) as a template lookup. Filters are the in-memory `SearchFilter::matches()` of ExactMatch,
//! PartialMatch, StartsWith, EndsWith and the comparison filters, case-insensitive by default like the
//! `*_ci` collation of the database (`getCaseSensitiveByCollation()`).

use std::cmp::Ordering;
use std::rc::Rc;

use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `ArrayList`: a list of template values held in memory.
#[derive(Clone, Default)]
pub struct ArrayList {
    /// The items, in list order.
    pub items: Vec<Value>,
}

/// a PHP exception of a list method (`InvalidArgumentException`)
pub type ListError = String;

impl ArrayList {
    /// `new ArrayList($items)`.
    pub fn new(items: Vec<Value>) -> ArrayList {
        ArrayList { items }
    }

    /// as a template value
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// `count()`.
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// `exists()`: whether the list has items.
    pub fn exists(&self) -> bool {
        !self.items.is_empty()
    }

    /// first(): null when empty
    pub fn first(&self) -> Value {
        self.items.first().cloned().unwrap_or(Value::Null)
    }

    /// `last()`: null when empty.
    pub fn last(&self) -> Value {
        self.items.last().cloned().unwrap_or(Value::Null)
    }

    /// `push($item)`: appends an item.
    pub fn push(&mut self, item: Value) {
        self.items.push(item);
    }

    /// limit($length, $offset)
    pub fn limit(&self, length: Option<i64>, offset: i64) -> Result<ArrayList, ListError> {
        let length = length.unwrap_or(self.items.len() as i64);
        if length < 0 {
            return Err(format!("$length can not be negative. {length} was provided."));
        }
        if offset < 0 {
            return Err(format!("$offset can not be negative. {offset} was provided."));
        }
        let items = self.items.iter().skip(offset as usize).take(length as usize).cloned().collect();
        Ok(ArrayList { items })
    }

    /// `reverse()`: a new list with the items in reverse order.
    pub fn reverse(&self) -> ArrayList {
        ArrayList { items: self.items.iter().rev().cloned().collect() }
    }

    /// column($colName)
    pub fn column(&self, col: &str, r: &Renderer) -> Vec<Value> {
        self.items.iter().map(|i| extract_value(i, col, r)).collect()
    }

    /// sort(...$args): `sort('Title')`, `sort('Title DESC')`, `sort('Title', 'DESC')`, `sort(['A' => 'ASC', …])`
    pub fn sort(&self, columns: &[(String, Option<String>)], r: &Renderer) -> Result<ArrayList, ListError> {
        let mut to_sort: Vec<(String, bool)> = vec![];
        for (column, direction) in columns {
            let (c, desc) = parse_sort_column(column, direction.as_deref())?;
            match to_sort.iter_mut().find(|(n, _)| *n == c) {
                Some(e) => e.1 = desc,
                None => to_sort.push((c, desc)),
            }
        }
        if to_sort.is_empty() {
            return Ok(self.clone());
        }
        // strtolower($this->extractValue($item, $column) ?? '') per column, then the original keys (array_multisort)
        let keys: Vec<Vec<String>> = self
            .items
            .iter()
            .map(|i| to_sort.iter().map(|(c, _)| extract_value(i, c, r).raw(r).to_lowercase()).collect())
            .collect();
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        order.sort_by(|&a, &b| {
            for (n, (_, desc)) in to_sort.iter().enumerate() {
                let o = php_compare(&keys[a][n], &keys[b][n]);
                let o = if *desc { o.reverse() } else { o };
                if o != Ordering::Equal {
                    return o;
                }
            }
            a.cmp(&b)
        });
        Ok(ArrayList { items: order.into_iter().map(|i| self.items[i].clone()).collect() })
    }

    /// filter() / filterAny() / exclude() / excludeAny() with `[key => value(s)]`
    pub fn filter_or_exclude(&self, filters: &[(String, PhpValue)], inclusive: bool, any: bool, r: &Renderer) -> Result<ArrayList, ListError> {
        let parsed: Vec<(Filter, &PhpValue)> = filters.iter().map(|(k, v)| Ok((Filter::parse(k)?, v))).collect::<Result<_, ListError>>()?;
        let has_null_filter = filters.iter().any(|(_, v)| match v {
            PhpValue::Array(a) => a.iter().any(|(_, x)| x.is_null()),
            v => v.is_null(),
        });
        let mut keep = vec![];
        for item in &self.items {
            let mut any_true = false;
            let mut any_false = false;
            for (filter, value) in &parsed {
                let extracted = to_php(&extract_value(item, &filter.field, r), r);
                let mut has_match = None;
                if filter.kind == FilterKind::Exact && (has_null_filter || extracted.is_null()) {
                    has_match = legacy_null_match(&extracted, value).map(|m| if filter.not { !m } else { m });
                }
                let has_match = has_match.unwrap_or_else(|| filter.matches(&extracted, value));
                if has_match {
                    any_true = true;
                } else {
                    any_false = true;
                }
                if any && has_match {
                    break;
                }
            }
            let is_match = if any { any_true } else { !any_false };
            if (inclusive && is_match) || (!inclusive && !is_match) {
                keep.push(item.clone());
            }
        }
        Ok(ArrayList { items: keep })
    }

    /// find($key, $value)
    pub fn find(&self, key: &str, value: &PhpValue, r: &Renderer) -> Result<Value, ListError> {
        Ok(self.filter_or_exclude(&[(key.to_string(), value.clone())], true, false, r)?.first())
    }

    /// byID($id)
    pub fn by_id(&self, id: &PhpValue, r: &Renderer) -> Result<Value, ListError> {
        self.find("ID", id, r)
    }
}

/// `$this->extractValue($item, $key)`: the item's field as a template lookup
pub fn extract_value(item: &Value, key: &str, r: &Renderer) -> Value {
    item.call(&key.to_lowercase(), &[], r).unwrap_or(Value::Null)
}

/// the PHP value of a template value (the raw field value)
pub fn to_php(v: &Value, r: &Renderer) -> PhpValue {
    match v {
        Value::Null => PhpValue::Null,
        Value::Bool(b) => PhpValue::Bool(*b),
        Value::Int(i) => PhpValue::Int(*i),
        Value::List(_) => PhpValue::arr(),
        v => PhpValue::Str(v.raw(r)),
    }
}

/// PHP 8 `<=>` of two strings (numeric strings compare as numbers)
pub fn php_compare(a: &str, b: &str) -> Ordering {
    match (crate::php_ops::numeric_str(a), crate::php_ops::numeric_str(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        _ => a.as_bytes().cmp(b.as_bytes()),
    }
}

/// ArrayList::parseSortColumn(): (column, descending)
fn parse_sort_column(column: &str, direction: Option<&str>) -> Result<(String, bool), ListError> {
    let (mut column, mut direction) = (column.to_string(), direction.map(str::to_string));
    if let Some(d) = direction.clone().filter(|d| !d.is_empty()) {
        if column.is_empty() || crate::php_ops::numeric_str(&column).is_some() {
            column = d;
            direction = None;
        }
    }
    let re = regex::Regex::new(r#"(?i)^("?([^"\s]+)"?\.)?"?(?P<column>[^"\s]+)"?(\s+(?P<direction>((asc)|(desc))(ending)?))?$"#).unwrap();
    let Some(m) = re.captures(&column) else { return Err("Invalid sort() column".into()) };
    let col = m.name("column").unwrap().as_str().to_string();
    if direction.as_deref().unwrap_or("").is_empty() {
        direction = m.name("direction").map(|d| d.as_str().to_string());
    }
    let d = direction.unwrap_or_default().to_lowercase();
    match d.as_str() {
        "" | "asc" | "ascending" => Ok((col, false)),
        "desc" | "descending" => Ok((col, true)),
        _ => Err("Invalid sort() direction".into()),
    }
}

#[derive(PartialEq, Clone, Copy)]
enum FilterKind {
    Exact,
    Partial,
    StartsWith,
    EndsWith,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
}

/// a SearchFilter of `Field:Filter:modifier` for in-memory matching
struct Filter {
    field: String,
    kind: FilterKind,
    not: bool,
    case_sensitive: bool,
}

impl Filter {
    /// ArrayList::createSearchFilter()
    fn parse(key: &str) -> Result<Filter, ListError> {
        let mut parts = key.split(':');
        let field = parts.next().unwrap_or("").to_string();
        let mut kind = FilterKind::Exact;
        let mut not = false;
        let mut case_sensitive = false;
        for (i, p) in parts.enumerate() {
            let k = match p.to_lowercase().trim_end_matches("filter") {
                "exactmatch" => Some(FilterKind::Exact),
                "partialmatch" => Some(FilterKind::Partial),
                "startswith" => Some(FilterKind::StartsWith),
                "endswith" => Some(FilterKind::EndsWith),
                "greaterthan" => Some(FilterKind::GreaterThan),
                "greaterthanorequal" => Some(FilterKind::GreaterThanOrEqual),
                "lessthan" => Some(FilterKind::LessThan),
                "lessthanorequal" => Some(FilterKind::LessThanOrEqual),
                _ => None,
            };
            match (i, k) {
                (0, Some(k)) => kind = k,
                _ => match p.to_lowercase().as_str() {
                    "not" => not = true,
                    "case" => case_sensitive = true,
                    "nocase" => case_sensitive = false,
                    m => return Err(format!("Unsupported modifier \"{m}\"")),
                },
            }
        }
        Ok(Filter { field, kind, not, case_sensitive })
    }

    /// SearchFilter::matches($objectValue)
    fn matches(&self, object: &PhpValue, filter_values: &PhpValue) -> bool {
        let values: Vec<PhpValue> = match filter_values {
            PhpValue::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
            v => vec![v.clone()],
        };
        let has = values.iter().any(|f| self.match_one(object, f));
        has != self.not
    }

    fn match_one(&self, object: &PhpValue, filter: &PhpValue) -> bool {
        let fold = |s: &str| if self.case_sensitive { s.to_string() } else { s.to_lowercase() };
        match self.kind {
            FilterKind::Exact => match (filter, object) {
                (PhpValue::Str(f), PhpValue::Str(o)) => fold(f) == fold(o),
                (f, o) if f.is_null() || o.is_null() => f.is_null() && o.is_null(),
                (f, o) => f.loose_eq(o),
            },
            FilterKind::Partial | FilterKind::StartsWith | FilterKind::EndsWith => {
                if let PhpValue::Bool(_) = object {
                    return self.kind == FilterKind::Partial && object.loose_eq(filter);
                }
                let (o, f) = (fold(&object.to_php_string()), fold(&filter.to_php_string()));
                match self.kind {
                    FilterKind::StartsWith => o.starts_with(&f),
                    FilterKind::EndsWith => o.ends_with(&f),
                    _ => o.contains(&f),
                }
            }
            _ => {
                let o = loose_cmp(object, filter);
                match self.kind {
                    FilterKind::GreaterThan => o == Ordering::Greater,
                    FilterKind::GreaterThanOrEqual => o != Ordering::Less,
                    FilterKind::LessThan => o == Ordering::Less,
                    _ => o != Ordering::Greater,
                }
            }
        }
    }
}

/// PHP 8 `<=>` of two scalars
fn loose_cmp(a: &PhpValue, b: &PhpValue) -> Ordering {
    match (a, b) {
        (PhpValue::Str(x), PhpValue::Str(y)) => php_compare(x, y),
        _ => match (a.as_number(), b.as_number()) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => a.to_php_string().as_bytes().cmp(b.to_php_string().as_bytes()),
        },
    }
}

/// ArrayList::performLegacyNullMatch()
fn legacy_null_match(object: &PhpValue, filter_values: &PhpValue) -> Option<bool> {
    let values: Vec<PhpValue> = match filter_values {
        PhpValue::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
        v => vec![v.clone()],
    };
    for f in &values {
        if !object.is_null() && !f.is_null() {
            continue;
        }
        if f.loose_eq(object) {
            return Some(true);
        }
    }
    if object.is_null() {
        Some(false)
    } else {
        None
    }
}

/// a template argument as a PHP value
pub fn arg_php(v: Option<&Value>, r: &Renderer) -> PhpValue {
    v.map(|v| to_php(v, r)).unwrap_or(PhpValue::Null)
}

fn arg_int(v: Option<&Value>, r: &Renderer) -> Option<i64> {
    match v? {
        Value::Null => None,
        Value::Int(i) => Some(*i),
        v => Some(PhpValue::Str(v.raw(r)).to_int()),
    }
}

/// `filter('Key', 'value')` or `filter(['Key' => 'value'])` from template arguments (two arguments only)
fn filter_args(args: &[Value], r: &Renderer) -> Result<Vec<(String, PhpValue)>, ListError> {
    match args {
        [k, v] => Ok(vec![(k.raw(r), to_php(v, r))]),
        _ => Err("filter takes one array or two arguments".into()),
    }
}

/// template lookups of an ArrayList (and of the lists that forward to one)
pub fn lookup(list: &ArrayList, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let ok = |res: Result<ArrayList, ListError>| Some(res.map(ArrayList::value).unwrap_or_else(|e| panic!("InvalidArgumentException: {e}")));
    Some(match name {
        "count" => Value::Int(list.count() as i64),
        "exists" => Value::Bool(list.exists()),
        "first" => list.first(),
        "last" => list.last(),
        "reverse" => list.reverse().value(),
        "limit" => return ok(list.limit(arg_int(args.first(), r), arg_int(args.get(1), r).unwrap_or(0))),
        "sort" | "orderby" => {
            let cols = match args {
                [] => vec![],
                [c] => vec![(c.raw(r), None)],
                [c, d] => vec![(c.raw(r), Some(d.raw(r)))],
                _ => panic!("InvalidArgumentException: This method takes zero, one or two arguments"),
            };
            return ok(list.sort(&cols, r));
        }
        "filter" => return ok(filter_args(args, r).and_then(|f| list.filter_or_exclude(&f, true, false, r))),
        "filterany" => return ok(filter_args(args, r).and_then(|f| list.filter_or_exclude(&f, true, true, r))),
        "exclude" => return ok(filter_args(args, r).and_then(|f| list.filter_or_exclude(&f, false, false, r))),
        "excludeany" => return ok(filter_args(args, r).and_then(|f| list.filter_or_exclude(&f, false, true, r))),
        "find" => list.find(&args.first().map(|a| a.raw(r)).unwrap_or_default(), &arg_php(args.get(1), r), r).unwrap_or(Value::Null),
        "byid" => list.by_id(&arg_php(args.first(), r), r).unwrap_or(Value::Null),
        "map" => {
            let key = args.first().map(|a| a.raw(r)).unwrap_or_else(|| "ID".into());
            let title = args.get(1).map(|a| a.raw(r)).unwrap_or_else(|| "Title".into());
            super::map::Map::new(list, &key, &title, r).value()
        }
        "column" => {
            let col = args.first().map(|a| a.raw(r)).unwrap_or_else(|| "ID".into());
            Value::List(Rc::new(list.column(&col, r)))
        }
        _ => return None,
    })
}

/// SilverStripe\\Model\\List\\ArrayList
pub const CLASS: &str = "SilverStripe\\Model\\List\\ArrayList";

impl ViewData for ArrayList {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, name, args, r)
    }
    fn exists(&self) -> bool {
        ArrayList::exists(self)
    }
    fn items(&self) -> Option<Vec<Value>> {
        Some(self.items.clone())
    }
    fn class_name(&self) -> Option<String> {
        Some(CLASS.into())
    }
    /// forTemplate(): renderWith(getViewerTemplates()) – MissingTemplateException without a template
    fn for_template(&self, r: &Renderer) -> String {
        crate::model::model_data::for_template(self.clone().value(), CLASS, r)
    }
}
