//! `ss-rust filters-cases <cases>` – ORM\Filters apply() / exclude() predicates for tools/filters-compare.sh.

use framework::orm::data_list::DataList;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::filters::search_filter::{create_search_filter, Clause};
use framework::orm::Stage;
use framework::php_serialize::{Key, PhpValue};
use serde_json::Value as Json;

pub fn to_php(v: &Json) -> PhpValue {
    match v {
        Json::Null => PhpValue::Null,
        Json::Bool(b) => PhpValue::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => PhpValue::Int(i),
            None => PhpValue::Float(n.as_f64().unwrap_or(0.0)),
        },
        Json::String(s) => PhpValue::Str(s.clone()),
        Json::Array(a) => PhpValue::list(a.iter().map(to_php).collect()),
        Json::Object(o) => PhpValue::Array(o.iter().map(|(k, v)| (Key::from_str(k), to_php(v))).collect()),
    }
}

pub fn run(cases: &str, ds: Option<&framework::orm::DataStore>) -> String {
    let mut out = String::new();
    for line in cases.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let (class, spec, json, mode) = (cols[0], cols[1], cols[2], cols[3]);
        out.push_str(&format!("=== {line}\n"));
        let value = to_php(&serde_json::from_str(json).unwrap());
        let mut list = DataList::create(class);
        let res = create_search_filter(spec, value).and_then(|f| {
            let clause = f.clause(&mut list, mode != "exclude")?;
            Ok((clause, f.is_empty(), !f.relation.is_empty()))
        });
        match res {
            Ok((clause, empty, relation)) => {
                let (predicate, params) = match &clause {
                    Clause::Where(p, v) => (p.clone(), v.clone()),
                    Clause::Having(..) => (String::new(), vec![]),
                };
                let res = PhpValue::list(vec![
                    if predicate.is_empty() { PhpValue::list(vec![]) } else { PhpValue::list(vec![PhpValue::list(vec![PhpValue::Str(predicate.clone()), PhpValue::list(params.clone())])]) },
                    PhpValue::Bool(empty),
                ]);
                out.push_str(&res.json_encode());
                out.push('\n');
                if !relation {
                    continue;
                }
                // a relation: its joins, the aggregate's HAVING / GROUP BY and the IDs the query finds
                for (kind, table, alias, on) in list.join_specs(Stage::Draft) {
                    out.push_str(&format!("JOIN {kind} {table} AS {alias} ON {on}\n"));
                }
                let list = match clause {
                    Clause::Where(p, _) if p.is_empty() => list,
                    Clause::Where(p, v) => list.where_(&p, v),
                    Clause::Having(p, v) => {
                        let base = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(class));
                        list.having(&p, v).group_by(&format!("\"{base}\".\"ID\""))
                    }
                };
                let (having, group_by) = list.having_and_group_by();
                for (p, v) in having {
                    out.push_str(&format!("HAVING {}\n", PhpValue::list(vec![PhpValue::Str(p.clone()), PhpValue::list(v.clone())]).json_encode()));
                }
                for g in group_by {
                    out.push_str(&format!("GROUPBY {g}\n"));
                }
                if let Some(ds) = ds {
                    match list.ids(ds) {
                        Ok(mut ids) => {
                            ids.sort();
                            out.push_str(&format!("IDS {}\n", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")));
                        }
                        // the exception class (the MySQL message differs between the drivers)
                        Err(e) => out.push_str(&format!("QUERY ERROR {}\n", e.to_string().split(':').next().unwrap_or_default())),
                    }
                }
            }
            Err(e) => out.push_str(&format!("EXCEPTION {e}\n")),
        }
    }
    out
}
