//! `ss-rust search-context <cases>` – SearchContext::getQuery() / getResults() of SiteTree's searchable
//! fields and default filters (sort, limit, an existing list), for tools/search-context/compare.sh.

use framework::json::Json;
use framework::orm::data_list::DataList;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::search::search_context::{LimitArg, SortArg};

/// `parse_str()` of the case's query string (`a[]=` lists)
fn params(qs: &str) -> Vec<(String, PhpValue)> {
    let mut out: Vec<(String, PhpValue)> = vec![];
    for (k, v) in framework::control::parse_query_pairs(qs) {
        match k.strip_suffix("[]") {
            Some(name) => match out.iter_mut().find(|(n, _)| n == name) {
                Some((_, PhpValue::Array(a))) => {
                    let i = a.len() as i64;
                    a.push((framework::php_serialize::Key::Int(i), PhpValue::Str(v)));
                }
                _ => out.push((name.to_string(), PhpValue::list(vec![PhpValue::Str(v)]))),
            },
            None => match out.iter_mut().find(|(n, _)| *n == k) {
                Some(slot) => slot.1 = PhpValue::Str(v),
                None => out.push((k, PhpValue::Str(v))),
            },
        }
    }
    out
}

struct NoGlobals;
impl framework::view::render::Globals for NoGlobals {
    fn global(&self, _: &str, _: &[framework::view::value::Value], _: &framework::view::render::Renderer) -> Option<framework::view::value::Value> {
        None
    }
}

/// BasicSearchContext over an ArrayList of ArrayData (fields Title, Note, Year): the IDs of the result
fn basic(params: Vec<(String, PhpValue)>, sort: SortArg<'_>, limit: LimitArg, r: &framework::view::render::Renderer) -> Result<Json, String> {
    use framework::model::array_data::ArrayData;
    use framework::model::list::array_list::{extract_value, to_php, ArrayList};
    use framework::search::basic_search_context::{ArraySearchList, BasicSearchContext};
    use framework::view::value::Value;
    let rows: [(i64, &str, i64, Value, Value); 8] = [
        (1, "alpha", 2021, Value::Int(12), Value::Null),
        (2, "Beta", 2020, Value::text("7.5"), Value::text("")),
        (3, "gamma", 2022, Value::Int(5), Value::text("x")),
        (4, "delta", 2020, Value::Int(20), Value::Null),
        (5, "Epsilon", 2021, Value::text("7.5"), Value::text("y")),
        (6, "zeta", 2022, Value::Int(100), Value::text("")),
        (7, "eta", 2020, Value::Int(3), Value::Null),
        (8, "theta", 2021, Value::Int(11), Value::text("z")),
    ];
    let items = rows
        .into_iter()
        .map(|(id, title, year, price, note)| ArrayData::new(vec![("ID", Value::Int(id)), ("Title", Value::text(title)), ("Year", Value::Int(year)), ("Price", price), ("Note", note)]).value())
        .collect();
    let ctx = framework::search::search_context::SearchContext::new("SilverStripe\\Model\\ArrayData", vec!["Title".into(), "Note".into(), "Year".into()], vec![], vec![]);
    let sort = match sort {
        SortArg::Sort(s) => Some(s),
        _ => None,
    };
    let list = BasicSearchContext::new(ctx).get_query(params, sort, limit, Some(ArraySearchList { list: ArrayList::new(items), r }))?.list;
    let ids: Vec<Json> = list.items.iter().map(|i| Json::Int(to_php(&extract_value(i, "ID", r), r).to_int())).collect();
    Ok(Json::Map(vec![("count".into(), Json::Int(list.count() as i64)), ("ids".into(), Json::List(ids))]))
}

pub fn run(engine: &framework::view::Engine, cases: &str, ds: &DataStore) -> String {
    let req = framework::control::RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = framework::view::render::Renderer::new(engine, &req, &globals);
    let mut out = String::new();
    for line in cases.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        out.push_str(&format!("=== {line}\n"));
        let p: Vec<&str> = line.split('\t').collect();
        let (method, sort, limit, qs) = (p[0], p[1], p[2], p.get(3).copied().unwrap_or(""));
        let sort = match sort {
            "false" => SortArg::False,
            "null" => SortArg::Null,
            s => SortArg::Sort(s),
        };
        let limit = if limit == "null" {
            LimitArg::None
        } else if limit.starts_with('{') {
            let j: serde_json::Value = serde_json::from_str(limit).unwrap();
            let n = |k: &str| j.get(k).and_then(|v| v.as_u64()).map(|v| v as usize);
            LimitArg::Array { limit: n("limit"), start: n("start") }
        } else {
            LimitArg::Length(limit.parse().unwrap())
        };
        if method == "basic" {
            let json = basic(params(qs), sort, limit, &r).unwrap_or_else(|e| Json::Map(vec![("EXCEPTION".into(), Json::str(e))]));
            out.push_str(&json.encode());
            out.push('\n');
            continue;
        }
        let mut ctx = cms::search::site_tree_search_context::SiteTreeSearchContext::default_for_site_tree().context;
        let result = if method == "getResults" {
            ctx.get_results(params(qs), sort, limit)
        } else {
            let existing = p.get(4).map(|c| DataList::create(c));
            ctx.get_query_with(params(qs), sort, limit, existing, None)
        };
        let json = match result.and_then(|l| {
            let ids = l.to_vec(ds).map_err(|e| e.message)?.iter().map(|x| Json::Int(x.id())).collect();
            let count = l.count(ds).map_err(|e| e.message)?;
            Ok(Json::Map(vec![("count".into(), Json::Int(count)), ("ids".into(), Json::List(ids))]))
        }) {
            Ok(j) => j,
            Err(e) => Json::Map(vec![("EXCEPTION".into(), Json::str(e))]),
        };
        out.push_str(&json.encode());
        out.push('\n');
    }
    out
}
