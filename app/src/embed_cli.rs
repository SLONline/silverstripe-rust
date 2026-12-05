//! `ss-rust embed-cases` – the `[embed]` shortcode (EmbedShortcodeProvider) and EmbedContainer of the cases of
//! tools/embed-cases.json, for tools/embed-compare.sh. The Embed service of a case answers with the
//! case's extractor (url, title, image, code) or its network error.

use std::sync::RwLock;

use serde_json::Value as Json;

use framework::control::RequestContext;
use framework::core::cache::adapters::ArrayCache;
use framework::view::embed::embed_container::{set_embed_service, EmbedCode, EmbedContainer, EmbedError, EmbedService, Extractor};
use framework::view::embed::embeddable::Embeddable;
use framework::view::render::{Globals, Renderer};
use framework::view::shortcodes::embed_shortcode_provider::handle_shortcode;
use framework::view::value::Value;
use framework::view::Engine;

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

static CASE: RwLock<Option<Json>> = RwLock::new(None);

struct CaseService;

impl EmbedService for CaseService {
    fn get(&self, _url: &str) -> Result<Extractor, EmbedError> {
        let case = CASE.read().unwrap().clone().unwrap_or(Json::Null);
        // a case without an extractor reads the URL (the embed/embed crate, over the network)
        if case.get("extractor").is_none() && case.get("error").is_none() {
            return framework::view::embed::embed_container::LibraryEmbedService.get(_url);
        }
        if let Some(error) = case["error"].as_str() {
            return Err(EmbedError { code: 0, message: error.to_string() });
        }
        let e = &case["extractor"];
        let s = |k: &str| e[k].as_str().map(str::to_string);
        Ok(Extractor {
            url: s("url").unwrap_or_default(),
            title: s("title"),
            image: s("image"),
            code: e.get("html").map(|h| EmbedCode { html: h.as_str().unwrap_or("").to_string(), width: e["width"].as_i64(), height: e["height"].as_i64() }),
        })
    }
}

static SERVICE: CaseService = CaseService;

pub fn run(engine: &Engine, cases_json: &str) -> String {
    set_embed_service(&SERVICE);
    let cases: Json = serde_json::from_str(cases_json).expect("cases json");
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    let cache = ArrayCache::new(0);
    let mut out = String::new();
    for case in cases.as_array().unwrap() {
        out.push_str(&format!("=== {}\n", case["name"].as_str().unwrap_or("")));
        *CASE.write().unwrap() = Some(case.clone());
        let args: Vec<(String, String)> = case["args"]
            .as_array()
            .map(|a| a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        let content = case["content"].as_str().unwrap_or("");
        out.push_str(&format!("shortcode: {}\n", handle_shortcode(&args, content, &r, Some(&cache))));
        // the second call reads the cache
        out.push_str(&format!("cached: {}\n", handle_shortcode(&args, content, &r, Some(&cache))));
        let c = EmbedContainer::new(case["container_url"].as_str().unwrap_or("https://e.com"));
        let result = (|| -> Result<(), EmbedError> {
            out.push_str(&format!("validate: {}\n", c.validate()?));
            out.push_str(&format!("type: {}\n", c.get_type()?));
            out.push_str(&format!("width: {}, height: {}\n", c.get_width()?, c.get_height()?));
            out.push_str(&format!("name: {}\n", c.get_name()?));
            out.push_str(&format!("preview: {}\n", c.get_preview_url(&engine.url_generator)?));
            Ok(())
        })();
        if let Err(e) = result {
            out.push_str(&format!("EXCEPTION Embed\\Http\\NetworkException: {}\n", e.message));
        }
    }
    out
}
