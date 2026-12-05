//! `ss-rust ssviewer-cases` – the SSViewer API (get_templates_by_class, themes, rewrite_hash_links,
//! getBaseTag, MissingTemplateException) as tools/ssviewer-php.php prints it, for tools/ssviewer-compare.sh

use std::collections::HashMap;

use framework::control::RequestContext;
use framework::php_serialize::{Key, PhpValue};
use framework::view::dev::ss_viewer_test_state::SSViewerTestState;
use framework::view::render::{Globals, Renderer};
use framework::view::ss_viewer::{self, RewriteHashLinks, SSViewer, TemplateCandidate};
use framework::view::value::Value;
use framework::view::Engine;

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

fn candidates_json(t: &[TemplateCandidate]) -> String {
    PhpValue::list(
        t.iter()
            .map(|(n, ty)| match ty {
                Some(ty) => PhpValue::Array(vec![(Key::Str("type".into()), PhpValue::str(*ty)), (Key::Int(0), PhpValue::str(n))]),
                None => PhpValue::str(n),
            })
            .collect(),
    )
    .json_encode()
}

fn strings_json(v: Vec<String>) -> String {
    PhpValue::list(v.into_iter().map(PhpValue::Str).collect()).json_encode()
}

fn var_export(r: Option<RewriteHashLinks>) -> &'static str {
    match r {
        None => "NULL",
        Some(RewriteHashLinks::On) => "true",
        Some(RewriteHashLinks::Off) => "false",
        Some(RewriteHashLinks::Php) => "'php'",
    }
}

pub fn run(engine: &Engine) -> String {
    let mut out = String::new();
    let classes: [(&str, &str, Option<&str>); 9] = [
        ("Page", "", None),
        ("PageController", "", None),
        ("PageController", "_Layout", Some("SilverStripe\\CMS\\Controllers\\ContentController")),
        ("SilverStripe\\Security\\Security", "", Some("SilverStripe\\Control\\Controller")),
        ("SilverStripe\\Forms\\Form", "_holder", Some("SilverStripe\\Forms\\Form")),
        ("SilverStripe\\Forms\\TextField", "_holder", Some("SilverStripe\\Forms\\FormField")),
        ("SilverStripe\\CMS\\Model\\RedirectorPage", "", Some("SilverStripe\\CMS\\Model\\SiteTree")),
        ("SilverStripe\\Admin\\LeftAndMain", "_Content", None),
        ("Nonexistent\\Klass", "", None),
    ];
    for (class, suffix, base) in classes {
        match ss_viewer::get_templates_by_class(class, suffix, base) {
            Ok(t) => {
                let base = base.map(|b| format!("'{}'", b.replace('\\', "\\\\"))).unwrap_or("NULL".into());
                out.push_str(&format!("get_templates_by_class({class}, '{suffix}', {base}): {}\n", candidates_json(&t)));
            }
            Err(e) => out.push_str(&format!("get_templates_by_class({class}) EXCEPTION: {e}\n")),
        }
    }
    out.push_str(&format!("get_themes: {}\n", strings_json(ss_viewer::get_themes())));
    ss_viewer::set_themes(vec!["a".into(), "$default".into()]);
    out.push_str(&format!("set_themes: {}\n", strings_json(ss_viewer::get_themes())));
    ss_viewer::add_themes(&["b".into(), "a".into(), "c".into()]);
    out.push_str(&format!("add_themes: {}\n", strings_json(ss_viewer::get_themes())));
    SSViewerTestState::reset();
    out.push_str(&format!("after SSViewerTestState: {}\n", strings_json(ss_viewer::get_themes())));
    out.push_str(&format!("getRewriteHashLinksDefault: {}\n", var_export(ss_viewer::get_rewrite_hash_links_default())));
    ss_viewer::set_rewrite_hash_links_default(Some(RewriteHashLinks::Php));
    out.push_str(&format!("setRewriteHashLinksDefault: {}\n", var_export(ss_viewer::get_rewrite_hash_links_default())));
    ss_viewer::set_rewrite_hash_links_default(None);
    out.push_str(&format!("getBaseTag: {}\n", ss_viewer::get_base_tag(false)));
    out.push_str(&format!("getBaseTag xhtml: {}\n", ss_viewer::get_base_tag(true)));
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    let cases: [Vec<TemplateCandidate>; 3] = [vec![], vec![("Nope".into(), None)], vec![("Nope".into(), None), ("Nope2".into(), Some("Includes"))]];
    for t in cases {
        match SSViewer::new(engine, t).process(&r, Value::Null, HashMap::new()) {
            Ok(html) => out.push_str(&format!("process: {} chars\n", html.len())),
            Err(e) => out.push_str(&format!("process EXCEPTION: {e}\n")),
        }
    }
    out
}
