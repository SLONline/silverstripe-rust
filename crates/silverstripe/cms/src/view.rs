//! Template-facing objects: SiteTree (Page), ContentController, SiteConfig, ArrayData/customise
//! and the global template providers.

use std::collections::HashMap;
use std::rc::Rc;

use super::model::{SiteTree, SiteTreeStore, HOMEPAGE_LINK};
pub use crate::model::site_tree::{PageData, Shortcodes};
use framework::orm::{DataStore, Stage};
pub use framework::view::globals::SiteGlobals;


use framework::view::render::Renderer;
use framework::view::value::{Value, ViewData};
pub use crate::controllers::content_controller::ControllerData;

/// VersionedStateExtension::updateLink()
pub fn versioned_link(st: &DataStore, link: String) -> String {
    versioned::versioned_state_extension::update_link(st.stage, st.archive_mode().as_ref(), link)
}

/// Request-wide state shared by all view objects of one request.
pub struct ReqState {
    /// The data store of the request.
    pub store: DataStore,
    /// The current page.
    pub current: Rc<SiteTree>,
    /// The `<meta name="generator">` content.
    pub generator: String,
}

/// Files and images in templates read through the request's data store
impl assets::FileEnv for ReqState {
    fn store(&self) -> &DataStore {
        &self.store
    }
}

pub(crate) fn arg_str(args: &[Value], i: usize, r: &Renderer) -> Option<String> {
    args.get(i).map(|a| a.raw(r))
}
pub(crate) fn arg_bool(args: &[Value], i: usize, r: &Renderer, d: bool) -> bool {
    match args.get(i) {
        None => d,
        Some(Value::Bool(b)) => *b,
        Some(v) => {
            let s = v.raw(r);
            !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false"))
        }
    }
}
pub(crate) fn arg_int(args: &[Value], i: usize, r: &Renderer, d: i64) -> i64 {
    args.get(i).and_then(|a| a.raw(r).parse().ok()).unwrap_or(d)
}

// ---------------------------------------------------------------------------------------------
// ArrayData / ModelData::customise()
// ---------------------------------------------------------------------------------------------

/// A value with fields added (`customise()`).
pub struct Customised {
    /// The customised value.
    pub base: Value,
    /// The added fields (lower-cased names).
    pub fields: HashMap<String, Value>,
}

impl ViewData for Customised {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if let Some(v) = self.fields.get(name) {
            return Some(v.clone());
        }
        self.base.call(name, args, r)
    }

    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if let Some(v) = self.fields.get(name) {
            return Some(v.clone());
        }
        self.base.call_as(name, orig, args, r)
    }
}

// ---------------------------------------------------------------------------------------------
// SiteConfig
// ---------------------------------------------------------------------------------------------


// ---------------------------------------------------------------------------------------------
// TemplateGlobalProvider implementations
// ---------------------------------------------------------------------------------------------


/// CLI `ss-rust image-tpl <FileID> [Stage]`: renders a template from stdin with `$Image` set to the
/// File record (tools/image-compare.sh compares it with tools/image-tpl-php.php); prints the
/// session grants afterwards as `GRANTS: [...]`.
pub fn image_template_cli(src: &str, id: i64, stage: Stage, conn: mysql::PooledConn, engine: &framework::view::Engine, generator: &str, env_type: &str) -> String {
    use framework::control::RequestContext;
    let mut store = DataStore::new(conn, engine.base_path.clone());
    store.stage = stage;
    let Some(page) = store.page_by_segment(HOMEPAGE_LINK, 0) else { return String::new() };
    let st = Rc::new(ReqState { store, current: page, generator: generator.to_string() });
    let globals = SiteGlobals { controller: Value::Null, viewer: None, env_type: env_type.to_string() };
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let _store = st.store.enter();
    let r = Renderer::new(engine, &req, &globals);
    let compiled = match engine.template_engine.compile(std::path::Path::new("cli.ss"), src) {
        Ok(c) => c,
        Err(e) => return format!("parse error: {e}"),
    };
    let tpl = framework::view::Template { path: "cli.ss".into(), compiled };
    let image = match assets::File::by_id(&st.store, id) {
        Some(f) => assets::FileData::value(f, st.clone()),
        None => Value::Null,
    };
    let mut overlay = HashMap::new();
    overlay.insert("image".to_string(), image);
    let out = r.render_template(&tpl, Value::Null, overlay);
    let grants: Vec<String> = assets::store::take_grants().iter().map(|g| format!("\"{}\":true", g.replace('/', "\\/"))).collect();
    let grants = if grants.is_empty() { "null".to_string() } else { format!("{{{}}}", grants.join(",")) };
    format!("{out}\nGRANTS: {grants}")
}
