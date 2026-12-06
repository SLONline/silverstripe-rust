//! `SilverStripe\ORM\Filters\SearchFilter` – a filter on one field of a model: its value (or range), its
//! modifiers (`not`, `case`, `nocase`) and the WHERE predicate apply() / exclude() add to a DataQuery
//! (MySQLDatabase::comparisonClause() / Database::nullCheckClause()).
//!
//! One struct serves every filter class; `Kind` selects the subclass behaviour. Relations (`Parent.Title`) are
//! joined with DataQuery::applyRelation() (DataList::apply_relation()); aggregates (`Children.Count()`) go to
//! HAVING with a GROUP BY of the base ID.

use crate::orm::data_list::DataList;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::field_type::db_field::DBField;
use crate::php_serialize::PhpValue;

const NS: &str = "SilverStripe\\ORM\\Filters\\";

/// The SearchFilter subclass a `Filter` behaves as.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// `ExactMatchFilter`: `=` / `IN (…)`
    ExactMatch,
    /// `PartialMatchFilter`: `LIKE '%value%'`
    PartialMatch,
    /// `StartsWithFilter`: `LIKE 'value%'`
    StartsWith,
    /// `EndsWithFilter`: `LIKE '%value'`
    EndsWith,
    /// `GreaterThanFilter`: `>`
    GreaterThan,
    /// `GreaterThanOrEqualFilter`: `>=`
    GreaterThanOrEqual,
    /// `LessThanFilter`: `<`
    LessThan,
    /// `LessThanOrEqualFilter`: `<=`
    LessThanOrEqual,
    /// `FulltextFilter`: `MATCH (…) AGAINST (?)`
    Fulltext,
    /// `WithinRangeFilter`: `>= min AND <= max`
    WithinRange,
}

impl Kind {
    /// the PHP short class name
    pub fn class_name(self) -> &'static str {
        match self {
            Kind::ExactMatch => "ExactMatchFilter",
            Kind::PartialMatch => "PartialMatchFilter",
            Kind::StartsWith => "StartsWithFilter",
            Kind::EndsWith => "EndsWithFilter",
            Kind::GreaterThan => "GreaterThanFilter",
            Kind::GreaterThanOrEqual => "GreaterThanOrEqualFilter",
            Kind::LessThan => "LessThanFilter",
            Kind::LessThanOrEqual => "LessThanOrEqualFilter",
            Kind::Fulltext => "FulltextFilter",
            Kind::WithinRange => "WithinRangeFilter",
        }
    }

    fn from_class(class: &str) -> Option<Kind> {
        let short = class.rsplit('\\').next().unwrap_or(class);
        [
            Kind::ExactMatch,
            Kind::PartialMatch,
            Kind::StartsWith,
            Kind::EndsWith,
            Kind::GreaterThan,
            Kind::GreaterThanOrEqual,
            Kind::LessThan,
            Kind::LessThanOrEqual,
            Kind::Fulltext,
            Kind::WithinRange,
        ]
        .into_iter()
        .find(|k| k.class_name() == short)
    }

    /// the `DataListFilter.<name>` Injector services (framework/_config/model.yml)
    pub fn from_service(name: &str) -> Option<Kind> {
        Kind::from_class(&format!("{name}Filter"))
    }

    fn is_partial(self) -> bool {
        matches!(self, Kind::PartialMatch | Kind::StartsWith | Kind::EndsWith)
    }

    /// ComparisonFilter (operator, inverse operator)
    fn comparison(self) -> Option<(&'static str, &'static str)> {
        match self {
            Kind::GreaterThan => Some((">", "<=")),
            Kind::GreaterThanOrEqual => Some((">=", "<")),
            Kind::LessThan => Some(("<", ">=")),
            Kind::LessThanOrEqual => Some(("<=", ">")),
            _ => None,
        }
    }

    /// getSupportedModifiers()
    pub fn supported_modifiers(self) -> &'static [&'static str] {
        if self == Kind::ExactMatch || self.is_partial() {
            &["not", "nocase", "case"]
        } else {
            &["not"]
        }
    }
}

/// a SearchFilter
#[derive(Clone, Debug)]
pub struct Filter {
    /// the filter class
    pub kind: Kind,
    /// getFullName()
    pub full_name: String,
    /// getName()
    pub name: String,
    /// the relation path before the field (`Parent.Title` → `["Parent"]`)
    pub relation: Vec<String>,
    /// (FUNCTION, column) of `Relation.Count()` / `Relation.Max(Field)`
    pub aggregate: Option<(String, Option<String>)>,
    /// getValue(): a scalar or an array of values
    pub value: PhpValue,
    /// getModifiers() (`not`, `case`, `nocase`)
    pub modifiers: Vec<String>,
    /// WithinRangeFilter::getMin()
    pub min: PhpValue,
    /// WithinRangeFilter::getMax()
    pub max: PhpValue,
}

/// the model a filter applies to: the class at the end of its relation, and the alias prefix of its joins
struct Ctx<'a> {
    list: &'a DataList,
    model: String,
    prefix: String,
}

/// where the clause of a filter goes: DataQuery::where() or applyAggregate() (having + groupby)
#[derive(Clone, Debug, PartialEq)]
pub enum Clause {
    /// a WHERE predicate and its parameters
    Where(String, Vec<PhpValue>),
    /// a HAVING predicate and its parameters (with a GROUP BY of the base ID)
    Having(String, Vec<PhpValue>),
}

/// addRelation() / addAggregate(): (name, relation, aggregate)
type ParsedName = (String, Vec<String>, Option<(String, Option<String>)>);

fn parse_name(full_name: &str) -> Result<ParsedName, String> {
    let (name, relation) = match full_name.rsplit_once('.') {
        Some(_) => {
            let mut parts: Vec<String> = full_name.split('.').map(String::from).collect();
            let name = parts.pop().unwrap_or_default();
            (name, parts)
        }
        None => (full_name.to_string(), vec![]),
    };
    if relation.is_empty() {
        return Ok((name, relation, None));
    }
    Ok((name, relation, parse_aggregate(full_name)?))
}

/// `/([A-Za-z]+)\(\s*(?:([A-Za-z_*][A-Za-z0-9_]*))?\s*\)$/`
fn parse_aggregate(full_name: &str) -> Result<Option<(String, Option<String>)>, String> {
    let malformed = || {
        if full_name.contains('(') {
            Err(format!("InvalidArgumentException: Malformed aggregate filter {full_name}"))
        } else {
            Ok(None)
        }
    };
    let Some(body) = full_name.strip_suffix(')') else { return malformed() };
    let Some(open) = body.rfind('(') else { return malformed() };
    let inner = body[open + 1..].trim_matches(|c: char| c.is_ascii_whitespace());
    let func: String = body[..open].chars().rev().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().chars().rev().collect();
    let column_ok = inner.is_empty()
        || (inner.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '*') && inner[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    // the whitespace around the column is \s*, inside it there is none
    if func.is_empty() || !column_ok || body[open + 1..].trim().contains(char::is_whitespace) {
        return malformed();
    }
    Ok(Some((func.to_uppercase(), (!inner.is_empty()).then(|| inner.to_string()))))
}

impl Filter {
    /// __construct($fullName, $value = false, $modifiers = []) – addRelation(), addAggregate(), setModifiers()
    pub fn new(kind: Kind, full_name: &str, value: PhpValue, modifiers: &[String]) -> Result<Filter, String> {
        let (name, relation, aggregate) = parse_name(full_name)?;
        let mut f = Filter { kind, full_name: full_name.into(), name, relation, aggregate, value, modifiers: vec![], min: PhpValue::Null, max: PhpValue::Null };
        f.set_modifiers(modifiers)?;
        Ok(f)
    }

    /// a filter of a class with no value and no modifiers (Injector::create($class, $name))
    pub fn named(kind: Kind, name: &str) -> Filter {
        let (n, relation, aggregate) = parse_name(name).unwrap_or_else(|_| (name.to_string(), vec![], None));
        Filter { kind, full_name: name.into(), name: n, relation, aggregate, value: PhpValue::Bool(false), modifiers: vec![], min: PhpValue::Null, max: PhpValue::Null }
    }

    /// setModifiers(): lowercased; unsupported ones throw
    pub fn set_modifiers(&mut self, modifiers: &[String]) -> Result<(), String> {
        let modifiers: Vec<String> = modifiers.iter().map(|m| m.to_lowercase()).collect();
        let allowed = self.kind.supported_modifiers();
        let unsupported: Vec<&str> = modifiers.iter().map(String::as_str).filter(|m| !allowed.contains(m)).collect();
        if !unsupported.is_empty() {
            return Err(format!("InvalidArgumentException: {NS}{} does not accept {} as modifiers", self.kind.class_name(), unsupported.join(", ")));
        }
        self.modifiers = modifiers;
        Ok(())
    }

    /// SearchFilter::matches($objectValue) of ExactMatchFilter, PartialMatchFilter (StartsWith /
    /// EndsWith) and ComparisonFilter; `by_collation` is getCaseSensitiveByCollation() (null without a
    /// database). Other filters throw BadMethodCallException.
    pub fn matches(&self, object: &PhpValue, by_collation: Option<bool>) -> Result<bool, String> {
        let values: Vec<PhpValue> = match &self.value {
            PhpValue::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
            v => vec![v.clone()],
        };
        let negated = self.modifiers.iter().any(|m| m == "not");
        let case_sensitive = self.case_sensitive().or(by_collation).unwrap_or(false);
        let fold = |s: &str| if case_sensitive { s.to_string() } else { s.to_lowercase() };
        let mut has_match = false;
        for f in &values {
            let does = match self.kind {
                Kind::ExactMatch => match (f, object) {
                    // preg_match('/^value$/u'): `$` also matches before a final newline
                    (PhpValue::Str(f), PhpValue::Str(o)) => {
                        let (f, o) = (fold(f), fold(o));
                        o == f || o == format!("{f}\n")
                    }
                    (f, o) if f.is_null() || o.is_null() => f.is_null() && o.is_null(),
                    (f, o) => f.loose_eq(o),
                },
                Kind::PartialMatch | Kind::StartsWith | Kind::EndsWith => {
                    if let PhpValue::Bool(_) = object {
                        self.kind == Kind::PartialMatch && object.loose_eq(f)
                    } else {
                        let (o, f) = (fold(&object.to_php_string()), fold(&f.to_php_string()));
                        match self.kind {
                            Kind::StartsWith => o.starts_with(&f),
                            Kind::EndsWith => o.ends_with(&f) || o.ends_with(&format!("{f}\n")),
                            _ => o.contains(&f),
                        }
                    }
                }
                Kind::GreaterThan => php_cmp(object, f) == std::cmp::Ordering::Greater,
                Kind::GreaterThanOrEqual => php_cmp(object, f) != std::cmp::Ordering::Less,
                Kind::LessThan => php_cmp(object, f) == std::cmp::Ordering::Less,
                Kind::LessThanOrEqual => php_cmp(object, f) != std::cmp::Ordering::Greater,
                Kind::Fulltext | Kind::WithinRange => {
                    return Err(format!("BadMethodCallException: matches is not implemented on {}", full_class(self.kind)));
                }
            };
            if does {
                has_match = true;
                break;
            }
        }
        Ok(has_match != negated)
    }

    /// getCaseSensitive(): `case` → true, `nocase` → false, else SearchFilter.default_case_sensitive (null)
    fn case_sensitive(&self) -> Option<bool> {
        if self.modifiers.iter().any(|m| m == "case") {
            Some(true)
        } else if self.modifiers.iter().any(|m| m == "nocase") {
            Some(false)
        } else {
            None
        }
    }

    /// `$this->model = $query->applyRelation($this->relation)`
    fn ctx<'a>(&self, list: &'a mut DataList) -> Result<Ctx<'a>, String> {
        let model = if self.relation.is_empty() { list.data_class().to_string() } else { list.apply_relation(&self.relation, false)? };
        Ok(Ctx { prefix: DataList::apply_relation_prefix(&self.relation), model, list })
    }

    /// getDbName() on the list's own model
    pub fn db_name(&self, list: &DataList) -> String {
        let cx = Ctx { list, model: list.data_class().to_string(), prefix: String::new() };
        self.db_name_in(&cx).unwrap_or_default()
    }

    /// getDbName(): the aggregate, `"prefixTable"."Field"` of the model's field, else the quoted name
    fn db_name_in(&self, cx: &Ctx) -> Result<String, String> {
        if self.name == "NULL" {
            return Ok(self.name.clone());
        }
        if let Some((function, column)) = &self.aggregate {
            let table = match column {
                Some(c) => DataObjectSchema::table_for_field(&cx.model, c),
                None => Some(DataObjectSchema::table_name(&DataObjectSchema::base_data_class(&cx.model))),
            };
            let Some(table) = table else {
                return Err(format!("InvalidArgumentException: Invalid column {} for aggregate function {function} on {}", column.as_deref().unwrap_or(""), cx.model));
            };
            let column = column.as_deref().map(|c| format!("\"{c}\"")).unwrap_or_else(|| "\"ID\"".into());
            return Ok(format!("{function}(\"{}{table}\".{column})", cx.prefix));
        }
        if self.relation.is_empty() {
            let has_field = self.name == "ID" || DataObjectSchema::field_spec(&cx.model, &self.name).is_some();
            if has_field {
                return Ok(cx.list.db_name(&self.name));
            }
        } else if DataObjectSchema::table_for_field(&cx.model, &self.name).is_some() {
            return DataObjectSchema::sql_column_for_field(&cx.model, &self.name, &cx.prefix).map_err(|e| format!("InvalidArgumentException: {e}"));
        }
        Ok(format!("\"{}\"", self.full_name.split('.').collect::<Vec<_>>().join("\".\"")))
    }

    /// FulltextFilter::getDbName(): the columns of a fulltext index named like the field
    fn fulltext_db_name(&self, cx: &Ctx) -> Result<String, String> {
        let indexes = DataObjectSchema::database_indexes(&cx.model, true);
        match indexes.iter().find(|(n, _)| *n == self.name) {
            Some((_, crate::orm::connect::db_schema_manager::IndexReq::Spec(index))) if !index.columns.is_empty() => {
                let table = if self.relation.is_empty() {
                    DataObjectSchema::field_spec(&cx.model, &index.columns[0])
                        .map(|_| cx.list.db_name(&index.columns[0]))
                        .and_then(|c| c.split('.').next().map(|t| t.trim_matches('"').to_string()))
                        .unwrap_or_default()
                } else {
                    format!("{}{}", cx.prefix, DataObjectSchema::table_for_field(&cx.model, &index.columns[0]).unwrap_or_default())
                };
                Ok(index.columns.iter().map(|c| format!("\"{table}\".\"{c}\"")).collect::<Vec<_>>().join(","))
            }
            _ => self.db_name_in(cx),
        }
    }

    /// getDbFormattedValue(): intval() for an aggregate, else `dbObject($name)->setValue($value)->RAW()`
    fn db_formatted_value(&self, cx: &Ctx) -> Result<PhpValue, String> {
        if self.aggregate.is_some() {
            return Ok(PhpValue::Int(self.value.to_int()));
        }
        let spec = if self.name == "ID" { Some("PrimaryKey".to_string()) } else { DataObjectSchema::field_spec(&cx.model, &self.name) };
        let Some(spec) = spec else {
            return Err("Error: Call to a member function RAW() on null".into());
        };
        Ok(DBField::try_create_field(&spec, self.value.clone(), &self.name)?.value)
    }

    /// isEmpty()
    pub fn is_empty(&self) -> bool {
        match self.kind {
            Kind::WithinRange => false,
            _ => matches!(&self.value, PhpValue::Null) || self.value == PhpValue::Str(String::new()) || matches!(&self.value, PhpValue::Array(a) if a.is_empty()),
        }
    }

    /// apply() on the list's own model: the WHERE predicate (a relation's joins are dropped)
    pub fn apply(&self, list: &DataList) -> Result<(String, Vec<PhpValue>), String> {
        Ok(match self.clause(&mut list.clone(), true)? {
            Clause::Where(p, v) | Clause::Having(p, v) => (p, v),
        })
    }

    /// exclude() on the list's own model
    pub fn exclude(&self, list: &DataList) -> Result<(String, Vec<PhpValue>), String> {
        Ok(match self.clause(&mut list.clone(), false)? {
            Clause::Where(p, v) | Clause::Having(p, v) => (p, v),
        })
    }

    /// apply() / exclude() on a DataQuery: joins the relation into the list and returns the clause
    pub fn clause(&self, list: &mut DataList, inclusive: bool) -> Result<Clause, String> {
        // PartialMatchFilter::apply() refuses aggregates before it looks at `not`
        if inclusive && self.kind.is_partial() && self.aggregate.is_some() {
            return Err(format!("InvalidArgumentException: Aggregate functions can only be used with comparison filters. See {}", self.full_name));
        }
        if self.modifiers.iter().any(|m| m == "not") {
            let mut f = self.clone();
            f.modifiers.retain(|m| m != "not");
            return f.clause(list, !inclusive);
        }
        self.one_or_many(list, inclusive)
    }

    /// alterDataQuery(): the list with the filter applied (where, or having + groupby for an aggregate)
    pub fn apply_to(&self, mut list: DataList, inclusive: bool) -> Result<DataList, String> {
        Ok(match self.clause(&mut list, inclusive)? {
            Clause::Where(p, _) if p.is_empty() => list,
            Clause::Where(p, v) => list.where_(&p, v),
            Clause::Having(p, v) => {
                // applyAggregate()
                let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(list.data_class()));
                list.having(&p, v).group_by(&format!("\"{base}\".\"ID\""))
            }
        })
    }

    /// `$this->aggregate ? $this->applyAggregate($query, $clause) : $query->where($clause)`
    fn where_or_having(&self, predicate: String, params: Vec<PhpValue>) -> Clause {
        if self.aggregate.is_some() {
            Clause::Having(predicate, params)
        } else {
            Clause::Where(predicate, params)
        }
    }

    fn one_or_many(&self, list: &mut DataList, inclusive: bool) -> Result<Clause, String> {
        if self.value.is_array() {
            return match self.kind {
                Kind::ExactMatch => self.exact_many(&self.ctx(list)?, inclusive),
                k if k.is_partial() => {
                    let (p, v) = self.partial_many(&self.ctx(list)?, inclusive)?;
                    Ok(Clause::Where(p, v))
                }
                k => Err(format!("InvalidArgumentException: {NS}{} can't be used to filter by a list of items.", k.class_name())),
            };
        }
        let cx = self.ctx(list)?;
        Ok(match self.kind {
            Kind::ExactMatch => self.exact_one(&cx, inclusive)?,
            k if k.is_partial() => {
                let clause = comparison_clause(&self.db_name_in(&cx)?, false, !inclusive, self.case_sensitive());
                let pattern = self.match_pattern(&self.value);
                // PartialMatchFilter::applyOne() keeps the aggregate, excludeOne() always uses where()
                if inclusive {
                    self.where_or_having(clause, vec![pattern])
                } else {
                    Clause::Where(clause, vec![pattern])
                }
            }
            Kind::Fulltext => {
                let not = if inclusive { "" } else { "NOT " };
                Clause::Where(format!("{not}MATCH ({}) AGAINST (?)", self.fulltext_db_name(&cx)?), vec![self.value.clone()])
            }
            Kind::WithinRange => {
                let d = self.db_name_in(&cx)?;
                let p = if inclusive { format!("{d} >= ? AND {d} <= ?") } else { format!("{d} < ? OR {d} > ?") };
                Clause::Where(p, vec![self.min.clone(), self.max.clone()])
            }
            k => {
                let (op, inverse) = k.comparison().expect("a comparison filter");
                let p = format!("{} {} ?", self.db_name_in(&cx)?, if inclusive { op } else { inverse });
                self.where_or_having(p, vec![self.db_formatted_value(&cx)?])
            }
        })
    }

    /// getMatchPattern()
    fn match_pattern(&self, value: &PhpValue) -> PhpValue {
        let v = value.to_php_string();
        PhpValue::Str(match self.kind {
            Kind::StartsWith => format!("{v}%"),
            Kind::EndsWith => format!("%{v}"),
            _ => format!("%{v}%"),
        })
    }

    /// ExactMatchFilter::oneFilter()
    fn exact_one(&self, cx: &Ctx, inclusive: bool) -> Result<Clause, String> {
        let field = self.db_name_in(cx)?;
        if self.value.is_null() {
            return Ok(Clause::Where(null_check_clause(&field, inclusive), vec![]));
        }
        let mut w = comparison_clause(&field, true, !inclusive, self.case_sensitive());
        if !inclusive {
            w.push_str(&format!(" OR {}", null_check_clause(&field, true)));
        }
        Ok(self.where_or_having(w, vec![self.value.clone()]))
    }

    /// ExactMatchFilter::manyFilter()
    fn exact_many(&self, cx: &Ctx, inclusive: bool) -> Result<Clause, String> {
        let field = self.db_name_in(cx)?;
        let all: Vec<PhpValue> = self.value.values();
        if all.is_empty() {
            return Err(format!("InvalidArgumentException: Cannot filter {field} against an empty set"));
        }
        let has_null = all.iter().any(PhpValue::is_null);
        let values: Vec<PhpValue> = all.into_iter().filter(|v| !v.is_null()).collect();
        let case = self.case_sensitive();
        let mut connective = "";
        let mut values_to_empty = false;
        let mut predicate = if values.is_empty() {
            String::new()
        } else if case.is_none() {
            let in_ = if self.use_placeholders(cx, &field, &values) {
                vec!["?"; values.len()].join(", ")
            } else {
                values_to_empty = true;
                values.iter().map(|v| v.to_php_string()).collect::<Vec<_>>().join(", ")
            };
            format!("{field} {}IN ({in_})", if inclusive { "" } else { "NOT " })
        } else {
            let clause = comparison_clause(&field, true, !inclusive, case);
            if values.len() > 1 {
                connective = if inclusive { " OR " } else { " AND " };
                vec![clause; values.len()].join(connective)
            } else {
                clause
            }
        };
        if has_null || !inclusive {
            let is_null = !has_null || inclusive;
            let null_condition = null_check_clause(&field, is_null);
            if predicate.is_empty() {
                predicate = null_condition;
            } else {
                if !connective.is_empty() && ((connective == " OR ") != is_null) {
                    predicate = format!("({predicate})");
                }
                predicate.push_str(if is_null { " OR " } else { " AND " });
                predicate.push_str(&null_condition);
            }
        }
        Ok(self.where_or_having(predicate, if values_to_empty { vec![] } else { values }))
    }

    /// ExactMatchFilter::usePlaceholders(): integer IDs of a PrimaryKey / ForeignKey column are inlined
    /// (DataList.use_placeholders_for_integer_ids = false)
    fn use_placeholders(&self, cx: &Ctx, column: &str, values: &[PhpValue]) -> bool {
        let Some(col) = column.strip_prefix('"').and_then(|c| c.strip_suffix('"')).and_then(|c| c.split_once("\".\"")).map(|(_, c)| c.to_string()) else {
            return true;
        };
        let spec = if col == "ID" { Some("PrimaryKey".to_string()) } else { DataObjectSchema::field_spec(&cx.model, &col) };
        let is_key = spec.is_some_and(|s| {
            let class = DBField::create_field(&s, PhpValue::Null, &col).class;
            matches!(class, crate::orm::field_type::db_field::FieldClass::PrimaryKey | crate::orm::field_type::db_field::FieldClass::ForeignKey)
        });
        if !is_key {
            return true;
        }
        // ctype_digit((string) $value) && $value == (int) $value
        !values.iter().all(|v| {
            let s = v.to_php_string();
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().is_ok()
        })
    }

    /// PartialMatchFilter::applyMany() (whereAny: `(a) OR (b)`) / excludeMany() (`a AND b`)
    fn partial_many(&self, cx: &Ctx, inclusive: bool) -> Result<(String, Vec<PhpValue>), String> {
        let clause = comparison_clause(&self.db_name_in(cx)?, false, !inclusive, self.case_sensitive());
        let values: Vec<PhpValue> = self.value.values().iter().map(|v| self.match_pattern(v)).collect();
        if values.is_empty() {
            // whereAny([]) / where('') add no clause
            return Ok((String::new(), values));
        }
        let predicate = if inclusive {
            format!("({})", vec![clause; values.len()].join(") OR ("))
        } else {
            vec![clause; values.len()].join(" AND ")
        };
        Ok((predicate, values))
    }
}

/// MySQLDatabase::comparisonClause($field, null, $exact, $negate, $caseSensitive, parameterised: true)
pub fn comparison_clause(field: &str, exact: bool, negate: bool, case_sensitive: Option<bool>) -> String {
    let comp = if exact && case_sensitive.is_none() {
        if negate { "!=" } else { "=" }.to_string()
    } else {
        let c = if case_sensitive == Some(true) { "LIKE BINARY" } else { "LIKE" };
        if negate { format!("NOT {c}") } else { c.to_string() }
    };
    format!("{field} {comp} ?")
}

/// Database::nullCheckClause()
pub fn null_check_clause(field: &str, is_null: bool) -> String {
    format!("{field} {}", if is_null { "IS NULL" } else { "IS NOT NULL" })
}

/// the SearchFilter API SearchContext uses
pub trait SearchFilter {
    /// the class name (Injector::create(get_class($filter), …) for match_any)
    fn class(&self) -> &'static str;
    /// getFullName(): the field the filter applies to
    fn name(&self) -> &str;
    /// set the full field name (`Relation.Field`); the relation path and aggregate are parsed again
    fn set_name(&mut self, name: &str);
    /// setValue()
    fn set_value(&mut self, value: PhpValue);
    /// getValue()
    fn get_value(&self) -> PhpValue;
    /// WithinRangeFilter::setMin(); ignored by other filters
    fn set_min(&mut self, _min: PhpValue) {}
    /// WithinRangeFilter::setMax(); ignored by other filters
    fn set_max(&mut self, _max: PhpValue) {}
    /// WithinRangeFilter::getMin(); NULL for other filters
    fn get_min(&self) -> PhpValue {
        PhpValue::Null
    }
    /// WithinRangeFilter::getMax(); NULL for other filters
    fn get_max(&self) -> PhpValue {
        PhpValue::Null
    }
    /// isEmpty()
    fn is_empty(&self) -> bool {
        false
    }
    /// apply(): joins the filter's relation into the list and returns the WHERE predicate (and its
    /// parameters); an aggregate goes to the list's HAVING; None where apply() throws
    fn predicate(&self, list: &mut DataList) -> Option<(String, Vec<PhpValue>)>;
    /// a new filter of the same class on another field (match_any)
    fn create(&self, name: &str) -> Box<dyn SearchFilter>;
    /// getModifiers()
    fn get_modifiers(&self) -> Vec<String> {
        vec![]
    }
}

/// the full class names, for SearchFilter::class()
fn full_class(kind: Kind) -> &'static str {
    match kind {
        Kind::ExactMatch => super::exact_match_filter::CLASS,
        Kind::PartialMatch => super::partial_match_filter::CLASS,
        Kind::StartsWith => "SilverStripe\\ORM\\Filters\\StartsWithFilter",
        Kind::EndsWith => "SilverStripe\\ORM\\Filters\\EndsWithFilter",
        Kind::GreaterThan => "SilverStripe\\ORM\\Filters\\GreaterThanFilter",
        Kind::GreaterThanOrEqual => "SilverStripe\\ORM\\Filters\\GreaterThanOrEqualFilter",
        Kind::LessThan => "SilverStripe\\ORM\\Filters\\LessThanFilter",
        Kind::LessThanOrEqual => "SilverStripe\\ORM\\Filters\\LessThanOrEqualFilter",
        Kind::Fulltext => "SilverStripe\\ORM\\Filters\\FulltextFilter",
        Kind::WithinRange => super::within_range_filter::CLASS,
    }
}

impl SearchFilter for Filter {
    fn class(&self) -> &'static str {
        full_class(self.kind)
    }
    fn get_modifiers(&self) -> Vec<String> {
        self.modifiers.clone()
    }
    fn name(&self) -> &str {
        &self.full_name
    }
    fn set_name(&mut self, name: &str) {
        let (n, relation, aggregate) = parse_name(name).unwrap_or_else(|_| (name.to_string(), vec![], None));
        self.name = n;
        self.relation = relation;
        self.aggregate = aggregate;
        self.full_name = name.into();
    }
    fn set_value(&mut self, value: PhpValue) {
        self.value = value;
    }
    fn get_value(&self) -> PhpValue {
        self.value.clone()
    }
    fn set_min(&mut self, min: PhpValue) {
        self.min = min;
    }
    fn set_max(&mut self, max: PhpValue) {
        self.max = max;
    }
    fn get_min(&self) -> PhpValue {
        self.min.clone()
    }
    fn get_max(&self) -> PhpValue {
        self.max.clone()
    }
    fn is_empty(&self) -> bool {
        Filter::is_empty(self)
    }
    fn predicate(&self, list: &mut DataList) -> Option<(String, Vec<PhpValue>)> {
        let mut joined = list.clone();
        match self.clause(&mut joined, true).ok()? {
            Clause::Where(p, v) => {
                *list = joined;
                (!p.is_empty()).then_some((p, v))
            }
            Clause::Having(p, v) => {
                let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(joined.data_class()));
                *list = joined.having(&p, v).group_by(&format!("\"{base}\".\"ID\""));
                None
            }
        }
    }
    fn create(&self, name: &str) -> Box<dyn SearchFilter> {
        let mut f = self.clone();
        f.set_name(name);
        Box::new(f)
    }
}

/// ComparisonFilter / ExactMatchFilter / PartialMatchFilter::isEmpty()
pub fn value_is_empty(v: &PhpValue) -> bool {
    match v {
        PhpValue::Null => true,
        PhpValue::Str(s) => s.is_empty(),
        PhpValue::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// the values of a filter value: an array's values, else the value
pub fn values_of(v: &PhpValue) -> Vec<PhpValue> {
    match v {
        PhpValue::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
        v => vec![v.clone()],
    }
}

/// Injector::create($filterClass, $name) for the filter classes searchable_fields name
pub fn create(class: &str, name: &str) -> Option<Box<dyn SearchFilter>> {
    Kind::from_class(class).map(|k| Box::new(Filter::named(k, name)) as Box<dyn SearchFilter>)
}

pub use crate::orm::filters::search_filterable::create_search_filter;

/// PHP 8 `<=>` of two scalar values (loose comparison)
pub fn php_cmp(a: &PhpValue, b: &PhpValue) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let num = |x: f64, y: f64| x.partial_cmp(&y).unwrap_or(Ordering::Equal);
    match (a, b) {
        (PhpValue::Null, PhpValue::Null) => Ordering::Equal,
        (PhpValue::Bool(_), _) | (_, PhpValue::Bool(_)) | (PhpValue::Null, PhpValue::Int(_) | PhpValue::Float(_)) | (PhpValue::Int(_) | PhpValue::Float(_), PhpValue::Null) => {
            a.truthy().cmp(&b.truthy())
        }
        (PhpValue::Null, _) => "".cmp(b.to_php_string().as_str()),
        (_, PhpValue::Null) => a.to_php_string().as_str().cmp(""),
        (PhpValue::Str(x), PhpValue::Str(y)) => match (crate::php_ops::numeric_str(x), crate::php_ops::numeric_str(y)) {
            (Some(x), Some(y)) => num(x, y),
            _ => x.as_bytes().cmp(y.as_bytes()),
        },
        (PhpValue::Str(x), _) => match crate::php_ops::numeric_str(x) {
            Some(x) => num(x, b.to_float()),
            None => x.as_bytes().cmp(b.to_php_string().as_bytes()),
        },
        (_, PhpValue::Str(y)) => match crate::php_ops::numeric_str(y) {
            Some(y) => num(a.to_float(), y),
            None => a.to_php_string().as_bytes().cmp(y.as_bytes()),
        },
        _ => num(a.to_float(), b.to_float()),
    }
}
