//! `ss-rust requirements-cases` – Requirements_Backend of the cases of tools/requirements-cases.json, for
//! tools/requirements-compare.sh: each case is a new backend, its calls, then getJavascript/getCSS/…,
//! includeInResponse and includeInHTML. Combined files go to a GeneratedAssetHandler in memory.

use std::cell::RefCell;
use std::rc::Rc;

use framework::control::RequestContext;
use framework::core::config::config::Config;
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::{Globals, Renderer};
use framework::view::requirements_backend::{key_str, Attributes, CombinedFileSpec, GeneratedAssetHandler, OrderedMap, RequirementsBackend, CLASS};
use framework::view::value::Value;
use framework::view::Engine;

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

#[derive(Default)]
struct MemoryAssetHandler {
    files: RefCell<Vec<(String, String)>>,
}

impl GeneratedAssetHandler for MemoryAssetHandler {
    fn get_content_url(&self, filename: &str, callback: &dyn Fn() -> Result<String, String>) -> Result<Option<String>, String> {
        if !self.files.borrow().iter().any(|(f, _)| f == filename) {
            let content = callback()?;
            self.files.borrow_mut().push((filename.to_string(), content));
        }
        Ok(Some(format!("/assets/{filename}")))
    }
    fn remove_content(&self, filename: &str) {
        self.files.borrow_mut().retain(|(f, _)| f != filename && !f.starts_with(&format!("{filename}/")));
    }
}

fn attrs(v: Option<&PhpValue>) -> Attributes {
    match v {
        Some(PhpValue::Array(a)) => a.iter().map(|(k, v)| (key_str(k), v.clone())).collect(),
        _ => vec![],
    }
}

fn s(v: Option<&PhpValue>) -> Option<String> {
    match v {
        None | Some(PhpValue::Null) => None,
        Some(v) => Some(v.to_php_string()),
    }
}

fn b(v: Option<&PhpValue>) -> bool {
    v.is_some_and(|v| v.truthy())
}

fn attrs_value(a: &Attributes) -> PhpValue {
    PhpValue::Array(a.iter().map(|(k, v)| (Key::Str(k.clone()), v.clone())).collect())
}

fn map_json<V>(m: &OrderedMap<V>, f: impl Fn(&V) -> PhpValue) -> String {
    PhpValue::Array(m.iter().map(|(k, v)| (k.clone(), f(v))).collect()).json_encode()
}

pub fn run(engine: &Engine, cases_json: &str) -> String {
    let cases = PhpValue::json_decode(cases_json).expect("cases json");
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    let locale = framework::view::i18n::default_locale(&engine.base_path);
    let default_html = "<html><head><title>T</title></head><body><p>a</p><script>var x;</script></body></html>";
    let mut out = String::new();
    for case in cases.values() {
        Config::nest();
        if let Some(PhpValue::Array(config)) = case.get("config") {
            for (name, value) in config {
                let v = match value {
                    PhpValue::Bool(b) => ::config::value::ConfigValue::Bool(*b),
                    PhpValue::Int(i) => ::config::value::ConfigValue::Int(*i),
                    v => ::config::value::ConfigValue::Str(v.to_php_string()),
                };
                Config::for_class(CLASS).set(&key_str(name), v);
            }
        }
        let handler = Rc::new(MemoryAssetHandler::default());
        let mut be = RequirementsBackend::default();
        be.set_asset_handler(handler.clone());
        *r.requirements.borrow_mut() = be;
        out.push_str(&format!("=== {}\n", case.get("name").map(|n| n.to_php_string()).unwrap_or_default()));
        for op in case.get("ops").map(|o| o.values()).unwrap_or_default() {
            let op = op.values();
            let m = op[0].to_php_string();
            let a = |i: usize| op.get(i);
            let mut be = r.requirements.borrow_mut();
            let result: Result<Option<PhpValue>, String> = (|| {
                match m.as_str() {
                    "javascript" => be.javascript_with(&s(a(1)).unwrap_or_default(), attrs(a(2))),
                    "css" => be.css_with(&s(a(1)).unwrap_or_default(), s(a(2)).as_deref(), attrs(a(3))),
                    "customScript" => be.custom_script(s(a(1)).unwrap_or_default(), s(a(2)).as_deref()),
                    "customScriptWithAttributes" => be.custom_script_with_attributes(s(a(1)).unwrap_or_default(), attrs(a(2)), s(a(3)).as_deref()),
                    "customCSS" => be.custom_css(s(a(1)).unwrap_or_default(), s(a(2)).as_deref()),
                    "insertHeadTags" => be.insert_head_tags(s(a(1)).unwrap_or_default(), s(a(2)).as_deref()),
                    "clear" => be.clear(s(a(1)).as_deref()),
                    "restore" => be.restore(),
                    "block" => be.block(&s(a(1)).unwrap_or_default()),
                    "unblock" => be.unblock(&s(a(1)).unwrap_or_default()),
                    "unblockAll" => be.unblock_all(),
                    "unsetJavascript" => be.unset_javascript(&s(a(1)).unwrap_or_default()),
                    "unsetCSS" => be.unset_css(&s(a(1)).unwrap_or_default()),
                    "setForceJSToBottom" => {
                        be.set_force_js_to_bottom(b(a(1)));
                    }
                    "setWriteJavascriptToBody" => {
                        be.set_write_javascript_to_body(b(a(1)));
                    }
                    "setCombinedFilesEnabled" => be.set_combined_files_enabled(b(a(1))),
                    "setWriteHeaderComment" => {
                        be.set_write_header_comment(b(a(1)));
                    }
                    "setSuffixRequirements" => be.set_suffix_requirements(b(a(1))),
                    "setCombinedFilesFolder" => be.set_combined_files_folder(s(a(1)).as_deref()),
                    "themedCSS" => be.themed_css(&s(a(1)).unwrap_or_default(), s(a(2)).as_deref())?,
                    "themedJavascript" => be.themed_javascript(&s(a(1)).unwrap_or_default(), s(a(2)).as_deref())?,
                    "add_i18n_javascript" => {
                        let ret = b(a(2));
                        let files = be.add_i18n_javascript(&s(a(1)).unwrap_or_default(), &locale, &locale, ret);
                        if ret {
                            return Ok(Some(PhpValue::list(files.into_iter().map(PhpValue::Str).collect())));
                        }
                    }
                    "combineFiles" => {
                        let files: Vec<CombinedFileSpec> = a(2)
                            .map(|f| f.values())
                            .unwrap_or_default()
                            .into_iter()
                            .map(|f| match &f {
                                PhpValue::Array(_) if f.has_key("path") => CombinedFileSpec::Typed(f.get("path").unwrap().to_php_string(), f.get("type").map(|t| t.to_php_string()).unwrap_or_default()),
                                PhpValue::Array(_) => {
                                    let v = f.values();
                                    CombinedFileSpec::Typed(v[0].to_php_string(), v.get(1).map(|t| t.to_php_string()).unwrap_or_default())
                                }
                                f => CombinedFileSpec::Path(f.to_php_string()),
                            })
                            .collect();
                        be.combine_files(&s(a(1)).unwrap_or_default(), &files, attrs(a(3)))?
                    }
                    "clearCombinedFiles" => be.clear_combined_files(),
                    "deleteAllCombinedFiles" => be.delete_all_combined_files(),
                    other => return Err(format!("unknown op {other}")),
                }
                Ok(None)
            })();
            match result {
                Ok(Some(v)) => out.push_str(&format!("{m}: {}\n", v.json_encode())),
                Ok(None) => {}
                Err(e) => out.push_str(&format!("{m} EXCEPTION: {e}\n")),
            }
        }
        {
            let be = r.requirements.borrow();
            out.push_str(&format!("javascript: {}\n", map_json(&be.get_javascript(), attrs_value)));
            out.push_str(&format!("css: {}\n", map_json(&be.get_css(), attrs_value)));
            out.push_str(&format!("provided: {}\n", PhpValue::Array(be.get_provided_scripts().into_iter().map(|p| (Key::Str(p.clone()), PhpValue::Str(p))).collect()).json_encode()));
            out.push_str(&format!("customScript: {}\n", map_json(&be.get_custom_scripts(), |v| PhpValue::str(v))));
            out.push_str(&format!("customCSS: {}\n", map_json(&be.get_custom_css(), |v| PhpValue::str(v))));
            out.push_str(&format!("headTags: {}\n", map_json(&be.get_custom_head_tags(), |v| PhpValue::str(v))));
            out.push_str(&format!("blocked: {}\n", map_json(be.get_blocked(), |v| PhpValue::Str(key_str(v)))));
            out.push_str(&format!(
                "combined: {}\n",
                map_json(&be.get_combined_files(), |c| PhpValue::assoc(vec![
                    ("files", PhpValue::list(c.files.iter().map(PhpValue::str).collect())),
                    ("type", PhpValue::str(&c.type_)),
                    ("options", attrs_value(&c.options)),
                ]))
            ));
        }
        let mut clone = r.requirements.borrow().clone();
        let html = case.get("html").map(|h| h.to_php_string()).unwrap_or(default_html.to_string());
        let included = clone.try_include_in_response().and_then(|headers| {
            let header = |n: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.clone()).unwrap_or_default();
            let mut o = format!("X-Include-JS: {}\n", header("x-include-js"));
            o.push_str(&format!("X-Include-CSS: {}\n", header("x-include-css")));
            o.push_str(&format!("html:\n{}\n", r.requirements.borrow_mut().try_include_in_html(html)?));
            Ok(o)
        });
        match included {
            Ok(o) => out.push_str(&o),
            Err(e) => out.push_str(&format!("include EXCEPTION: {e}\n")),
        }
        let mut files = handler.files.borrow().clone();
        files.sort();
        for (f, content) in files {
            out.push_str(&format!("--- generated {f}\n{content}\n"));
        }
        Config::unnest();
    }
    out
}
