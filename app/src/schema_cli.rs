//! `ss-rust schema-cases`: DataObjectSchema and DataList::eagerLoad() / EagerLoadedList commands of
//! tools/schema-php.php (same commands, same output), compared by tools/schema-compare.sh. Reads only.

use framework::orm::data_list::DataList;
use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::{DataObjectSchema as S, DATA_OBJECT};
use framework::orm::eager_loaded_list::{EagerLoaded, EagerLoadedList};
use framework::orm::DataStore;
use framework::php_serialize::{Key, PhpValue};

fn s(v: &str) -> PhpValue {
    PhpValue::Str(v.to_string())
}

fn assoc(pairs: Vec<(String, PhpValue)>) -> PhpValue {
    PhpValue::Array(
        pairs
            .into_iter()
            .map(|(k, v)| {
                // PHP array keys: a decimal integer string is an int key
                let key = match k.parse::<i64>() {
                    Ok(i) if i.to_string() == k => Key::Int(i),
                    _ => Key::Str(k),
                };
                (key, v)
            })
            .collect(),
    )
}

fn specs(pairs: Vec<(String, String)>) -> PhpValue {
    assoc(pairs.into_iter().map(|(k, v)| (k, PhpValue::Str(v))).collect())
}

fn list(items: Vec<PhpValue>) -> PhpValue {
    PhpValue::Array(items.into_iter().enumerate().map(|(i, v)| (Key::Int(i as i64), v)).collect())
}

fn opt(v: Option<String>) -> PhpValue {
    v.map(PhpValue::Str).unwrap_or(PhpValue::Null)
}

fn key_string(k: Key) -> String {
    match k {
        Key::Int(i) => i.to_string(),
        Key::Str(s) => s,
    }
}

fn j(v: PhpValue) -> String {
    v.json_encode()
}

/// a command argument as PHP's arg(): null/true/false, an integer, a JSON array, else the string
fn arg(v: &str) -> PhpValue {
    match v {
        "null" => PhpValue::Null,
        "true" => PhpValue::Bool(true),
        "false" => PhpValue::Bool(false),
        _ if regex::Regex::new(r"^-?\d+$").unwrap().is_match(v) => PhpValue::Int(v.parse().unwrap_or(0)),
        _ if v.starts_with('[') || v.starts_with('{') => json_to_php(&serde_json::from_str(v).unwrap_or(serde_json::Value::Null)),
        _ => s(v),
    }
}

fn json_to_php(v: &serde_json::Value) -> PhpValue {
    match v {
        serde_json::Value::Null => PhpValue::Null,
        serde_json::Value::Bool(b) => PhpValue::Bool(*b),
        serde_json::Value::Number(n) => n.as_i64().map(PhpValue::Int).unwrap_or_else(|| PhpValue::Float(n.as_f64().unwrap_or(0.0))),
        serde_json::Value::String(x) => s(x),
        serde_json::Value::Array(a) => list(a.iter().map(json_to_php).collect()),
        serde_json::Value::Object(o) => assoc(o.iter().map(|(k, v)| (k.clone(), json_to_php(v))).collect()),
    }
}

/// `Field=value&…` (a value with commas is a list)
fn filters_of(f: &str) -> Vec<(String, PhpValue)> {
    let mut out: Vec<(String, PhpValue)> = vec![];
    for kv in f.split('&').filter(|kv| !kv.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        let v = if v.contains(',') { list(v.split(',').map(arg).collect()) } else { arg(v) };
        // a PHP array: a repeated key keeps its place and takes the last value
        match out.iter_mut().find(|(n, _)| n == k) {
            Some(e) => e.1 = v,
            None => out.push((k.to_string(), v)),
        }
    }
    out
}

fn describe_record(o: &DataObject) -> String {
    format!("{}#{}", o.class(), o.id())
}

fn describe_list(l: &EagerLoadedList) -> String {
    format!("EagerLoadedList<{}>[{}]", l.data_class(), l.to_vec().iter().map(|o| o.id().to_string()).collect::<Vec<_>>().join(","))
}

fn describe(d: &EagerLoaded) -> String {
    match d {
        EagerLoaded::Record(o) => describe_record(&o.borrow()),
        EagerLoaded::List(l) => describe_list(&l.borrow()),
    }
}

fn describe_opt(o: Option<DataObject>) -> String {
    o.map(|o| describe_record(&o)).unwrap_or_else(|| "NULL".into())
}

fn dump_chain(out: &mut String, o: &DataObject, chain: &[&str], indent: &str) {
    let rel = chain[0];
    let Some(d) = o.get_eager_loaded_data(rel) else {
        out.push_str(&format!("{indent}{rel}: (not loaded)\n"));
        return;
    };
    out.push_str(&format!("{indent}{rel}: {}\n", describe(d)));
    if chain.len() == 1 {
        return;
    }
    let items: Vec<DataObject> = match d {
        EagerLoaded::Record(o) => vec![o.borrow().clone()],
        EagerLoaded::List(l) => l.borrow().to_vec(),
    };
    for item in items {
        out.push_str(&format!("{indent}  {}\n", describe_record(&item)));
        dump_chain(out, &item, &chain[1..], &format!("{indent}    "));
    }
}

fn eager_list(class: &str, chains: &str, wh: &str) -> Result<DataList, String> {
    let mut l = DataList::create(class).sort("ID", "ASC");
    if !wh.is_empty() && wh != "-" {
        let f = filters_of(wh);
        l = l.filter_by(&f.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>())?;
    }
    let chains: Vec<(&str, Option<framework::orm::data_list::EagerLoadCallback>)> = chains.split(',').map(|c| (c, None)).collect();
    l.eager_load(&chains)
}

fn index_json(v: &framework::orm::connect::db_schema_manager::IndexReq) -> PhpValue {
    use framework::orm::connect::db_schema_manager::IndexReq;
    match v {
        IndexReq::False => PhpValue::Bool(false),
        IndexReq::Spec(spec) => assoc(vec![("type".into(), s(&spec.ty)), ("columns".into(), list(spec.columns.iter().map(|c| s(c)).collect()))]),
    }
}

fn many_many_json(c: framework::orm::data_object_schema::ManyManyComponent) -> PhpValue {
    assoc(vec![
        ("relationClass".into(), s(c.relation_class)),
        ("parentClass".into(), s(&c.parent_class)),
        ("childClass".into(), s(&c.child_class)),
        ("parentField".into(), s(&c.parent_field)),
        ("childField".into(), s(&c.child_field)),
        ("join".into(), s(&c.join)),
    ])
}

fn agg(a: &[&str], i: usize) -> bool {
    a.get(i).map(|x| *x == "1").unwrap_or(true)
}

fn command(ds: &DataStore, out: &mut String, cmd: &str, a: &[&str]) -> Result<Option<String>, String> {
    let arg0 = a.first().copied().unwrap_or("");
    let arg1 = a.get(1).copied().unwrap_or("");
    let known = |c: &str| S::spec(c).is_some() || c == DATA_OBJECT;
    Ok(Some(match cmd {
        "tableName" => {
            if !known(arg0) {
                return Err(format!("ReflectionException: Class \"{arg0}\" does not exist"));
            }
            j(opt(S::table_name_or_null(arg0)))
        }
        "baseDataClass" => {
            if !known(arg0) {
                return Err(format!(
                    "TypeError: get_parent_class(): Argument #1 ($object_or_class) must be an object or a valid class name, string given"
                ));
            }
            j(s(&S::base_data_class(arg0)))
        }
        "baseDataTable" => j(s(&S::base_data_table(arg0))),
        "classHasTable" => j(PhpValue::Bool(arg0 != DATA_OBJECT && S::spec(arg0).is_some() && !S::database_fields(arg0).is_empty())),
        "tableClass" => j(opt(S::table_class(arg0))),
        "fieldSpecs" => j(specs(S::field_specs_with_options(arg0, arg1.parse().unwrap_or(0)))),
        "fieldSpec" => j(opt(S::field_spec_with_options(arg0, arg1, a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0)))),
        "databaseFields" => j(specs(S::database_fields_aggregated(arg0, agg(a, 1)))),
        "compositeFields" => j(specs(S::composite_fields(arg0, agg(a, 1)))),
        "databaseIndexes" => j(assoc(S::database_indexes(arg0, agg(a, 1)).iter().map(|(k, v)| (k.clone(), index_json(v))).collect())),
        "databaseField" => j(opt(S::database_fields_aggregated(arg0, agg(a, 2)).into_iter().find(|(n, _)| n == arg1).map(|(_, x)| x))),
        "compositeField" => j(opt(S::composite_fields(arg0, agg(a, 2)).into_iter().find(|(n, _)| n == arg1).map(|(_, x)| x))),
        "tableForField" => j(opt(S::table_for_field(arg0, arg1))),
        "classForField" => j(opt(S::class_for_field(arg0, arg1))),
        "sqlColumnForField" => j(s(&S::sql_column_for_field(arg0, arg1, a.get(2).copied().unwrap_or("")).map_err(|e| format!("InvalidArgumentException: {e}"))?)),
        "manyManyComponent" => j(S::many_many_component_any(arg0, arg1)?.map(many_many_json).unwrap_or(PhpValue::Null)),
        "manyManyExtraFieldsForComponent" => j(S::many_many_extra_fields_for_component(arg0, arg1).map(specs).unwrap_or(PhpValue::Null)),
        "hasOneComponent" => j(opt(S::has_one_component(arg0, arg1))),
        "hasOneComponentHandlesMultipleRelations" => j(PhpValue::Bool(S::has_one_component_handles_multiple_relations(arg0, arg1))),
        "unaryComponent" => j(opt(S::unary_component(arg0, arg1))),
        "hasManyComponent" => j(opt(S::has_many_component_spec(arg0, arg1, agg(a, 2)))),
        "belongsToComponent" => j(opt(S::belongs_to_component(arg0, arg1, agg(a, 2)))),
        "getRemoteJoinField" => {
            let (_, field, poly) = S::belongs_to_and_has_many_details(arg0, arg1, a.get(2).copied().unwrap_or("has_many")).map_err(|e| format!("Exception: {e}"))?;
            j(list(vec![s(&field), PhpValue::Bool(poly)]))
        }
        "getHasManyComponentDetails" => {
            let (_, field, poly) = S::has_many_details(arg0, arg1).map_err(|e| format!("Exception: {e}"))?;
            j(assoc(vec![
                ("joinField".into(), s(&field)),
                ("relationField".into(), PhpValue::Null),
                ("classField".into(), if poly { s(&format!("{field}Class")) } else { PhpValue::Null }),
                ("polymorphic".into(), PhpValue::Bool(poly)),
                ("needsRelation".into(), PhpValue::Bool(false)),
            ]))
        }
        "deriveIndexFromSort" => {
            let mode = a.last().copied().unwrap_or("");
            let fields: Vec<(String, String)> = match arg(arg1) {
                PhpValue::Array(x) => x.into_iter().map(|(k, v)| (key_string(k), v.to_php_string())).collect(),
                _ => vec![],
            };
            let raw = a[2..a.len().saturating_sub(1).max(2)].join(" ");
            let sort = match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(serde_json::Value::String(x)) => x,
                Ok(v @ (serde_json::Value::Array(_) | serde_json::Value::Object(_))) => match json_to_php(&v) {
                    PhpValue::Array(x) => S::normalised_sort_array(&x.into_iter().map(|(k, v)| (key_string(k), v.to_php_string())).collect::<Vec<_>>()),
                    _ => String::new(),
                },
                _ => raw,
            };
            let r = S::derive_index_from_sort_checked(arg0, &fields, &sort, mode).map_err(|e| format!("InvalidArgumentException: {e}"))?;
            j(assoc(r.iter().map(|(k, v)| (k.clone(), index_json(&framework::orm::connect::db_schema_manager::IndexReq::Spec(v.clone())))).collect()))
        }
        "eager" => {
            let l = eager_list(arg0, arg1, a.get(2).copied().unwrap_or("")).map_err(|e| e.to_string())?;
            for o in l.to_vec(ds).map_err(|e| e.to_string())? {
                out.push_str(&format!("{}\n", describe_record(&o)));
                for chain in arg1.split(',') {
                    let parts: Vec<&str> = chain.split('.').collect();
                    dump_chain(out, &o, &parts, "  ");
                }
            }
            return Ok(None);
        }
        "elist" => return elist(ds, a).map(Some),
        _ => "unknown command".into(),
    }))
}

fn elist(ds: &DataStore, a: &[&str]) -> Result<String, String> {
    let o = eager_list(a[0], a[2], &format!("ID={}", a[1]))?.first(ds).map_err(|e| e.to_string())?;
    let rel = a[2].split('.').next().unwrap_or("");
    let mut v = match o.as_ref().and_then(|o| o.get_eager_loaded_list(rel)) {
        Some(l) => l,
        None => {
            let d = o.as_ref().and_then(|o| o.get_eager_loaded_data(rel)).map(describe).unwrap_or_else(|| "NULL".into());
            return Ok(format!("not an EagerLoadedList: {d}"));
        }
    };
    let mut ops: Vec<&str> = a[3..].to_vec();
    let last = ops.pop().unwrap_or("ids");
    let t: Vec<&str> = last.splitn(3, ':').collect();
    let other_ids = |class: &str, f: &str| -> Result<Vec<PhpValue>, String> {
        let f = filters_of(f);
        let l = DataList::create(class).filter_by(&f.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>())?;
        l.column(ds, "ID").map_err(|e| e.to_string())
    };
    for op in ops {
        let sorting = op.starts_with("sort:");
        let rest = op.split_once(':').map(|(_, r)| r).unwrap_or("");
        let x: Vec<String> = op.splitn(3, ':').map(|y| if sorting { y.trim_matches('"').replace('~', " ") } else { y.to_string() }).collect();
        let x: Vec<&str> = x.iter().map(|y| y.as_str()).collect();
        let x1 = x.get(1).copied().unwrap_or("");
        let x2 = x.get(2).copied().unwrap_or("");
        let f = |p: &str| filters_of(p);
        let refs = |p: &Vec<(String, PhpValue)>| -> Vec<(String, PhpValue)> { p.clone() };
        v = match x[0] {
            "filter" | "filterAny" | "exclude" | "excludeAny" | "addFilter" => {
                let parsed = refs(&f(&op[x[0].len() + 1..]));
                let pairs: Vec<(&str, PhpValue)> = parsed.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                match x[0] {
                    "filter" => v.filter(Some(ds), &pairs)?,
                    "filterAny" => v.filter_any(Some(ds), &pairs)?,
                    "exclude" => v.exclude(Some(ds), &pairs)?,
                    "excludeAny" => v.exclude_any(Some(ds), &pairs)?,
                    _ => v.add_filter(Some(ds), &pairs)?,
                }
            }
            "filter2" | "exclude2" => {
                let (k, val) = x1.split_once('=').unwrap_or((x1, ""));
                let pairs = [(k, arg(val))];
                if x[0] == "filter2" { v.filter(Some(ds), &pairs)? } else { v.exclude(Some(ds), &pairs)? }
            }
            "sort" => {
                if x.len() > 2 {
                    v.sort_by(x1, x2)?
                } else {
                    match arg(x1) {
                        PhpValue::Null => v.sort(None)?,
                        other => v.sort(Some(&other.to_php_string()))?,
                    }
                }
            }
            "sortArr" => {
                let cols: Vec<(String, String)> = match arg(rest) {
                    PhpValue::Array(arr) => arr.into_iter().map(|(k, d)| (key_string(k), d.to_php_string())).collect(),
                    _ => vec![],
                };
                v.sort_columns(cols)?
            }
            "reverse" => v.reverse(),
            "limit" => {
                let len = match arg(x1) {
                    PhpValue::Null => None,
                    other => Some(other.to_int()),
                };
                v.limit_signed(len, x2.parse().unwrap_or(0))?
            }
            "byIDs" => v.by_ids(&x1.split(',').map(|i| i.parse().unwrap_or(0)).collect::<Vec<i64>>()),
            "filterByList" => v.filter_by_list(Some(ds), Some(x1), other_ids(x1, x2)?, "ID", "ID")?,
            "excludeByList" => v.exclude_by_list(Some(ds), Some(x1), other_ids(x1, x2)?, "ID", "ID")?,
            "subtract" => v.subtract(Some(ds), x1, other_ids(x1, x2)?)?,
            _ => v,
        };
    }
    let t1 = t.get(1).copied().unwrap_or("");
    let t2 = t.get(2).copied().unwrap_or("");
    let r = match t[0] {
        "ids" => return Ok(v.to_vec().iter().map(|o| o.id().to_string()).collect::<Vec<_>>().join(",")),
        "count" => PhpValue::Int(v.count() as i64),
        "exists" => PhpValue::Bool(v.exists()),
        "first" => return Ok(describe_opt(v.first())),
        "last" => return Ok(describe_opt(v.last())),
        "byID" => return Ok(describe_opt(v.by_id(t1.parse().unwrap_or(0)))),
        "find" => return Ok(describe_opt(v.find(Some(ds), t1, arg(t2))?)),
        "hasID" => PhpValue::Bool(v.has_id(t1.parse().unwrap_or(0))),
        "column" => list(v.column(t1)?),
        "columnUnique" => list(v.column_unique(t1)?),
        "map" => assoc(v.map(t1, if t2.is_empty() { "Title" } else { t2 })),
        "max" => v.max(t1)?,
        "min" => v.min(t1)?,
        "avg" => v.avg(ds, t1).map_err(|e| e.to_string())?,
        "sum" => v.sum(ds, t1).map_err(|e| e.to_string())?,
        "canFilterBy" => PhpValue::Bool(v.can_filter_by(t1)),
        "canSortBy" => PhpValue::Bool(v.can_sort_by(t1)),
        "extraFields" => specs(v.get_extra_fields()?),
        "extraData" => assoc(v.get_extra_data(t1.parse().unwrap_or(0))?),
        "relation" => return Ok(v.relation(t1)?.map(|l| describe_list(&l)).unwrap_or_else(|| "(DB query)".into())),
        "offsetExists" => PhpValue::Bool(v.offset_exists(t1.parse().unwrap_or(0))?),
        "offsetGet" => return Ok(describe_opt(v.offset_get(t1.parse().unwrap_or(0)))),
        "nestedRows" => list(v.to_nested_array().iter().map(|r| r.iter().find(|(k, _)| k == "ID").map(|(_, x)| x.clone()).unwrap_or(PhpValue::Null)).collect()),
        _ => return Ok("?".into()),
    };
    Ok(match r {
        PhpValue::Str(x) => x,
        other => j(other),
    })
}

pub fn run(ds: &DataStore, script: &str) -> String {
    let mut out = String::new();
    for line in script.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push_str(&format!("> {line}\n"));
        let parts: Vec<&str> = line.split_whitespace().collect();
        match command(ds, &mut out, parts[0], &parts[1..]) {
            Ok(None) => {}
            Ok(Some(r)) => out.push_str(&format!("{r}\n")),
            Err(e) => out.push_str(&format!("error {e}\n")),
        }
    }
    out
}
