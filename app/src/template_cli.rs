//! `ss-rust template-cases <file>` – SSTemplateParser / SSTemplateEngine / ScopeManager over fixed data, compared with
//! tools/template-php.php by tools/template-compare.sh (`¶` in a case is a new line).

use std::collections::HashMap;

use framework::control::RequestContext;
use framework::model::array_data::ArrayData;
use framework::model::list::array_list::ArrayList;
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::Engine;
use template_engine::SSTemplateEngine;

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

fn item(title: &str, num: i64, children: &[&str]) -> Value {
    let children = children.iter().map(|c| ArrayData::new(vec![("Title", Value::text(*c))]).value()).collect();
    ArrayData::new(vec![("Title", Value::text(title)), ("Num", Value::Int(num)), ("Children", ArrayList::new(children).value())]).value()
}

pub fn run(engine: &Engine, cases: &str) -> String {
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    // a new object for each case, as `$data()` in PHP (a template may change its ModelData state)
    let data = || ArrayData::new(vec![
        ("Title", Value::text("Hello & <World>")),
        ("Name", Value::text("Hello")),
        ("Num", Value::Int(5)),
        ("Zero", Value::Int(0)),
        ("Str5", Value::text("5")),
        ("Float", Value::text("7.5")),
        ("Empty", Value::text("")),
        ("Null", Value::Null),
        ("T", Value::Bool(true)),
        ("F", Value::Bool(false)),
        ("Html", Value::html("<b>bold</b>")),
        ("Items", ArrayList::new(vec![item("a", 1, &["a1", "a2"]), item("b", 2, &[]), item("c", 3, &["c1"])]).value()),
        ("Rec", ArrayData::new(vec![("Name", Value::text("inner")), ("Deep", ArrayData::new(vec![("Name", Value::text("deep"))]).value())]).value()),
    ])
    .value();
    let mut out = String::new();
    for line in cases.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        out.push_str(&format!("=== {line}\n"));
        match SSTemplateEngine::default().render_string(&r, &line.replace('¶', "\n"), data(), HashMap::new()) {
            // an exception thrown while rendering (PHP: the catch in tools/template-php.php)
            Ok(s) => match r.take_exception() {
                Some(e) => out.push_str(&format!("EXCEPTION {e}")),
                None => out.push_str(&s),
            },
            Err(e) => out.push_str(&format!("EXCEPTION SilverStripe\\TemplateEngine\\Exception\\SSTemplateParseException: {e}")),
        }
        out.push('\n');
    }
    out
}
