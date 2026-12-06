//! `SilverStripe\CMS\Controllers\ContentController` – the front-end controller of a SiteTree record:
//! init() (homepage redirect, canView) and the index action's rendering (getViewer()).

use std::collections::HashMap;
use std::rc::Rc;

use framework::control::RequestContext;
use framework::orm::DataStore;
use framework::view::render::Renderer;
use framework::view::value::Value;
use framework::view::Engine;

use crate::controller::AppConfig;
use crate::controllers::model_as_controller::ModelAsController;
use crate::controllers::root_url_controller::RootURLController;
use crate::model::{SiteTree, SiteTreeStore};
use crate::view::{arg_int, PageData, ReqState, SiteGlobals};
use framework::control::{absolute_url, join_links};
use framework::orm::Stage;
use framework::view::value::{raw2xml, ViewData};
use siteconfig::{SiteConfigData, SiteConfigStore};

/// what init() decided
pub enum InitResult {
    /// carry on with the action
    Continue,
    /// the homepage reached through its own URL: 301 to "/" (with the GET vars)
    RedirectToRoot,
    /// canView() failed: Security::permissionFailure()
    PermissionFailure,
}

/// `SilverStripe\CMS\Controllers\ContentController`
pub struct ContentController;

impl ContentController {
    /// init(): `is_at_root` – the request came through RootURLController; `has_action` – the URL has
    /// an Action parameter
    pub fn init(store: &DataStore, page: &SiteTree, is_at_root: bool, has_action: bool) -> InitResult {
        if RootURLController::should_be_on_root(page, is_at_root) && !has_action {
            return InitResult::RedirectToRoot;
        }
        if !store.can_view(page) {
            return InitResult::PermissionFailure;
        }
        InitResult::Continue
    }

    /// getViewer('index'): the record's templates, then the controller's
    pub fn get_viewer(page: &SiteTree) -> Vec<(String, Option<&'static str>)> {
        let mut candidates: Vec<(String, Option<&'static str>)> = vec![];
        templates_by_class(&page.ancestry(), &mut candidates);
        templates_by_class(&ModelAsController::controller_for(page), &mut candidates);
        candidates
    }

    /// handleAction('index'): the page rendered with getViewer()
    pub fn render(page: Rc<SiteTree>, store: DataStore, req: &RequestContext, engine: &Engine, cfg: &AppConfig) -> String {
        Self::render_with(page, store, req, engine, cfg, None, HashMap::new())
    }

    /// `templates`: renderWith() candidates instead of getViewer('index');
    /// `fragments`: `customise()` data, seen by the main template and its Layout
    pub fn render_with(
        page: Rc<SiteTree>,
        store: DataStore,
        req: &RequestContext,
        engine: &Engine,
        cfg: &AppConfig,
        templates: Option<Vec<(String, Option<&'static str>)>>,
        fragments: HashMap<String, Value>,
    ) -> String {
        let st = Rc::new(ReqState { store, current: page, generator: cfg.generator.clone() });
        Self::render_in(st, req, engine, cfg, templates, fragments)
    }

    /// render_with() in a request state the caller made (for `customise()` data built from it)
    pub fn render_in(
        st: Rc<ReqState>,
        req: &RequestContext,
        engine: &Engine,
        cfg: &AppConfig,
        templates: Option<Vec<(String, Option<&'static str>)>>,
        fragments: HashMap<String, Value>,
    ) -> String {
        let _ = cfg;
        let page = st.current.clone();
        let candidates = templates.unwrap_or_else(|| Self::get_viewer(&page));
        let page_val = PageData::value(page, &st);
        let controller = Value::Obj(Rc::new(ControllerData { page: page_val, st: st.clone() }));
        let globals = SiteGlobals { controller: controller.clone(), viewer: st.store.viewer.clone(), env_type: cfg.env_type.clone() };
        // the DataStore that DataLists of the templates query ($List)
        let _store = st.store.enter();
        let r = Renderer::new(engine, req, &globals);

        let Some(main) = engine.find_template_typed(&candidates, None) else {
            return String::new();
        };
        // getSubtemplateFor(): only untyped candidates, searched as Layout / Content
        let untyped: Vec<(String, Option<&'static str>)> = candidates.iter().filter(|c| c.1.is_none()).cloned().collect();
        for sub in ["Content", "Layout"] {
            if let Some(tpl) = engine.find_template_typed(&untyped, Some(sub)) {
                let model = controller.clone();
                let fragments = fragments.clone();
                r.underlay.borrow_mut().insert(
                    sub.to_ascii_lowercase(),
                    Rc::new(move |r: &Renderer| Value::html(r.render_template(&tpl, model.clone(), fragments.clone()))),
                );
            }
        }
        r.process(&main, controller, fragments)
    }
}

/// SSViewer::get_templates_by_class($class, '', $baseClass) for an ancestry (class first)
fn templates_by_class(ancestry: &[&str], out: &mut Vec<(String, Option<&'static str>)>) {
    for class in ancestry {
        out.push((class.to_string(), None));
        out.push((class.to_string(), Some("Includes")));
        // `/^(?<name>.+[^\\])_?Controller$/iU` – PageController looks for Page too
        let lc = class.to_ascii_lowercase();
        if lc.ends_with("controller") {
            let mut name = &class[..class.len() - "controller".len()];
            if name.ends_with('_') && name.len() > 1 {
                name = &name[..name.len() - 1];
            }
            if !name.is_empty() && !name.ends_with('\\') {
                out.push((name.to_string(), None));
            }
        }
    }
}

// ContentController's template side (the data record is the failover)

/// A ContentController as template data (the page is the failover).
pub struct ControllerData {
    /// The page record (`$dataRecord`).
    pub page: Value,
    /// The request state.
    pub st: Rc<ReqState>,
}

impl ControllerData {
    /// ContentController::getMenu()
    fn menu(&self, level: i64) -> Value {
        let st = &self.st;
        let pages: Vec<Rc<SiteTree>> = if level == 1 {
            st.store.menu_root()
        } else {
            let mut stack = vec![st.current.clone()];
            let mut pid = st.current.parent_id;
            while let Some(p) = st.store.page_by_id(pid) {
                pid = p.parent_id;
                stack.insert(0, p);
            }
            match stack.get((level - 2).max(0) as usize) {
                Some(p) if level >= 2 => st.store.children(p.id).as_ref().clone(),
                _ => vec![],
            }
        };
        Value::List(Rc::new(
            pages
                .into_iter()
                .filter(|p| st.store.can_view(p))
                .map(|p| PageData::value(p, st))
                .collect(),
        ))
    }
}

impl ControllerData {
    /// ContentController::SilverStripeNavigator()
    fn navigator(&self, r: &Renderer) -> Value {
        let store = &self.st.store;
        let Some(m) = &store.viewer else { return Value::Null };
        if !(m.check(&["CMS_ACCESS_CMSMain"]) || m.check(&["VIEW_DRAFT_CONTENT"])) {
            return Value::Null;
        }
        {
            let mut req = r.requirements.borrow_mut();
            r.engine.require("css", &["silverstripe/cms: client/dist/styles/SilverStripeNavigator.css".into()], &mut req);
            r.engine.require("javascript", &["silverstripe/cms: client/dist/js/SilverStripeNavigator.js".into()], &mut req);
        }
        let rec = &self.st.current;
        let abs = r.req.absolute_base_url();
        let mut items = String::new();
        let mut message = String::new();
        let t = |k: &str, d: &str| r.engine.translate(k, d);
        let wont = t("SilverStripe\\Admin\\Navigator\\SilverStripeNavigatorItem.WONT_BE_SHOWN", "Note: this message will not be shown to your visitors");
        // SilverStripeNavigatorItem_CMSLink (priority 10)
        if !rec.is_redirector() {
            items.push_str(&format!(
                "<a href=\"{abs}/admin/pages/edit/show/{}\">{}</a>",
                rec.id,
                t("SilverStripe\\CMS\\Controllers\\ContentController.CMS", "CMS")
            ));
        }
        // Versioned::get_by_stage(): the stage records (and their links) are read outside the archive mode
        let archived = store.archive_mode().is_some();
        store.with_versioned_mode(|| {
            store.set_stage(store.stage);
            // SilverStripeNavigatorItem_StageLink (20) and _LiveLink (30)
            for (stage, q, key, title) in [
                (Stage::Draft, "?stage=Stage", "SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_StageLink.DRAFT_SITE", "Draft Site"),
                (Stage::Live, "?stage=Live", "SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_LiveLink.PUBLISHED_SITE", "Published Site"),
            ] {
                let Some(p) = store.page_in_stage(rec.id, stage) else { continue };
                // isActive(): Versioned::get_stage() is null in the archive mode, which counts as live
                let active = if archived { stage == Stage::Live } else { store.stage == stage };
                let link = join_links(&[&absolute_url(&abs, &PageData::link(store, &p, None)), q]);
                let title = t(key, title);
                items.push_str(&format!(
                    "<a {} href=\"{}\">{title}</a>",
                    if active { "class=\"current\" " } else { "" },
                    raw2xml(&link)
                ));
                if active {
                    message = format!("<div id=\"SilverStripeNavigatorMessage\" title=\"{wont}\">{title}</div>");
                }
            }
            // SilverStripeNavigatorItem_ArchiveLink (40): in neither stage (the page holder of a Security page,
            // ID < 0) – always active; getMessage() only with an archived date
            if !rec.is_redirector() && store.page_in_stage(rec.id, Stage::Draft).is_none() && store.page_in_stage(rec.id, Stage::Live).is_none() {
                // getArchiveDate(): the LastEdited of the latest version
                let date = store.latest_version(rec.id).and_then(|p| p.last_edited.clone()).unwrap_or_default();
                let link = join_links(&[&absolute_url(&abs, &PageData::link(store, rec, None)), &format!("?archiveDate={}", framework::control::urlencode(&date))]);
                items.push_str(&format!(
                    "<a class=\"ss-ui-button current\" href=\"{}\" target=\"_blank\">{}</a>",
                    raw2xml(&link),
                    t("SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_ArchiveLink.PREVIEW", "Preview version")
                ));
            }
        });
        let logout = format!("/Security/logout?SecurityID={}", store.security_id.clone().unwrap_or_default());
        let login_msg = format!(
            "{} {} {} - <a href=\"{}\">{}</a>",
            t("SilverStripe\\CMS\\Controllers\\ContentController.LOGGEDINAS", "Logged in as"),
            raw2xml(m.first_name.as_deref().unwrap_or("")),
            raw2xml(m.surname.as_deref().unwrap_or("")),
            raw2xml(&logout),
            t("SilverStripe\\CMS\\Controllers\\ContentController.LOGOUT", "Log out")
        );
        let view_in = t("SilverStripe\\CMS\\Controllers\\ContentController.VIEWPAGEIN", "View Page in:");
        Value::html(format!(
            "\t\t\t\t<div id=\"SilverStripeNavigator\">\n\t\t\t\t\t<div class=\"holder\">\n\t\t\t\t\t<div id=\"logInStatus\">\n\t\t\t\t\t\t{login_msg}\n\t\t\t\t\t</div>\n\n\t\t\t\t\t<div id=\"switchView\" class=\"bottomTabs\">\n\t\t\t\t\t\t{view_in}\n\t\t\t\t\t\t{items}\n\t\t\t\t\t</div>\n\t\t\t\t\t</div>\n\t\t\t\t</div>\n\t\t\t\t\t{message}"
        ))
    }
}

impl ViewData for ControllerData {
    /// a template step: the controller's own methods, then the failover's lookup of the name as it is spelled
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.own(name, args, r).or_else(|| self.page.call_as(name, orig, args, r))
    }

    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.own(name, args, r).or_else(|| self.page.call(name, args, r))
    }
}

impl ControllerData {
    /// the methods of the controller itself
    fn own(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "menu" => return Some(self.menu(arg_int(args, 0, r, 1))),
            "siteconfig" => return Some(Value::Obj(Rc::new(SiteConfigData(self.st.store.site_config())))),
            "contentlocale" => return Some(Value::text("en-US")),
            "data" => return Some(self.page.clone()),
            "silverstripenavigator" => return Some(self.navigator(r)),
            _ => {}
        }
        // failover to dataRecord (the caller)
        None
    }
}
