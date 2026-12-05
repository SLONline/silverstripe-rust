//! `ss-rust list-cases <file>` – templates over Model\List (ArrayList, GroupedList, PaginatedList), compared with
//! tools/list-php.php by tools/list-compare.sh.

use std::collections::HashMap;
use std::path::PathBuf;

use framework::control::RequestContext;
use framework::model::array_data::ArrayData;
use framework::model::list::array_list::ArrayList;
use framework::model::list::grouped_list::GroupedList;
use framework::model::list::paginated_list::PaginatedList;
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::{Engine, Template};

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

fn items() -> Vec<Value> {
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
    rows.into_iter()
        .map(|(id, title, year, price, note)| {
            ArrayData::new(vec![("ID", Value::Int(id)), ("Title", Value::text(title)), ("Year", Value::Int(year)), ("Price", price), ("Note", note)]).value()
        })
        .collect()
}

fn paged(vars: &[(&str, &str)]) -> Value {
    let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    // HTTPRequest::getURL(true): the path and http_build_query() of the GET vars
    let query: Vec<String> = vars.iter().map(|(k, v)| format!("{k}={}", v.replace(' ', "+"))).collect();
    let url = if query.is_empty() { "blog".to_string() } else { format!("blog?{}", query.join("&")) };
    let mut p = PaginatedList::new(ArrayList::new(items()), vars, &url);
    p.set_page_length(3);
    p.value()
}

pub fn run(engine: &Engine, cases: &str) -> String {
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    let data = ArrayData::new(vec![
        ("Items", ArrayList::new(items()).value()),
        ("Grouped", GroupedList::new(ArrayList::new(items())).value()),
        ("Paged", paged(&[("x", "a b"), ("start", "3")])),
        ("Paged0", paged(&[])),
        ("PagedLast", paged(&[("start", "6")])),
    ])
    .value();
    let mut out = String::new();
    for line in cases.lines().filter(|l| !l.is_empty()) {
        out.push_str(&format!("=== {line}\n"));
        let tpl = Template { path: PathBuf::new(), compiled: Box::new(template_engine::ss_template_parser::parse(line).unwrap()) };
        out.push_str(&r.render_template(&tpl, data.clone(), HashMap::new()));
        out.push('\n');
    }
    out
}
