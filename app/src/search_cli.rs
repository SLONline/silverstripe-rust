//! `ss-rust search-cases <cases>` – SearchForm / ContentControllerSearchExtension / MySQLDatabase::searchEngine()
//! for tools/search-compare.sh (the case format is in tools/search-php.php).

use cms::model::SiteTreeStore;
use cms::search::content_controller_search_extension::search_form;
use cms::search::search_form::{add_stars_to_keywords, SearchForm};
use framework::control::RequestContext;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::Engine;

struct NoGlobals;

impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

pub fn run(ds: DataStore, e: &Engine, cases: &str) -> String {
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(e, &req, &globals);
    let mut out = String::new();
    for line in cases.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        out.push_str(&format!("=== {line}\n"));
        let c: Vec<&str> = line.split('\t').collect();
        match c[0] {
            "keywords" => out.push_str(&format!("{}\n", PhpValue::str(&add_stars_to_keywords(c[1])).json_encode())),
            "results" => {
                ds.set_stage(if c[1] == "Live" { Stage::Live } else { Stage::Draft });
                let mut form = SearchForm::new(e, None, "SearchForm", None, None);
                if let Some(classes) = c.get(4).filter(|s| !s.is_empty()) {
                    let classes: Vec<String> = serde_json::from_str(classes).unwrap_or_default();
                    if let Err(msg) = form.classes_to_search(&classes) {
                        out.push_str(&format!("EXCEPTION BadMethodCallException: {msg}\n"));
                        continue;
                    }
                }
                let start = c.get(3).filter(|s| !s.is_empty()).copied();
                match form.get_results(&ds, Some(c[2]), start) {
                    Ok(res) => {
                        let rows = res
                            .items
                            .iter()
                            .map(|o| PhpValue::list(vec![PhpValue::str(o.class()), PhpValue::Int(o.id()), o.get_field("Title")]))
                            .collect();
                        let v = PhpValue::list(vec![PhpValue::Int(res.total_items), PhpValue::Int(res.page_start), PhpValue::Int(res.page_length), PhpValue::list(rows)]);
                        out.push_str(&format!("{}\n", v.json_encode()));
                    }
                    // the database's own message (the query text is formatted differently)
                    Err(err) => {
                        // like the PHP harness: a DatabaseException's last line (MySQL's own message)
                        let msg = if err.class.ends_with("DatabaseException") { err.message.trim().lines().last().unwrap_or("") } else { err.message.as_str() };
                        out.push_str(&format!("EXCEPTION {}: {msg}\n", err.class))
                    }
                }
            }
            "form" => {
                ds.set_stage(Stage::Live);
                let id: i64 = c[1].parse().unwrap_or(0);
                let Some(page) = ds.page_by_id(id) else {
                    out.push_str("EXCEPTION no page\n");
                    continue;
                };
                let link = cms::view::PageData::link(&ds, &page, Some("SearchForm"));
                let search = c.get(2).filter(|s| !s.is_empty()).copied();
                let form = search_form(e, &link, search);
                out.push_str(&format!("{}\n", form.form.for_template(&r)));
            }
            _ => out.push_str("EXCEPTION unknown case\n"),
        }
    }
    out
}
