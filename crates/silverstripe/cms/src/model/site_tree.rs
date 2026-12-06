//! `SilverStripe\CMS\Model\SiteTree` – the write side: its DataObject config (db, has_many,
//! defaults, extensions) and the behaviour of onBeforeWrite (Sort, URLSegment, Title,
//! validURLSegment, fields_ignored_by_versioning, sanitiseExtraMeta), validate, onBeforeDelete
//! (strict hierarchy), onAfterDelete (dependent pages) and onAfterPublish (live sort order).
//! The read side: the records of the current stage (SiteTreeStore) and the template side (PageData).
//!
//! Differences from PHP:
//! - BackLinkTracking() only loads parent records of classes registered with the Rust ORM.
//! - validURLSegment: Controller::hasActionTemplate() is not checked; the controller actions are
//!   the ones of the controllers of this site (dumped from PHP).
//! - the `[embed]` shortcode cache flush is not ported.

use framework::forms::validation::{ValidationResult, TYPE_ERROR};
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError, CHANGE_STRICT, CHANGE_VALUE};
use framework::orm::data_object_schema::{ClassSpec, DataObjectSchema, Lit, DATA_OBJECT};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::parsers::filter_interface::FilterInterface;
use framework::view::parsers::html_value::HtmlValue;
use framework::view::parsers::url_segment_filter::URLSegmentFilter;
use html5::dom::{NodeData, NodeId, DOCUMENT};

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use mysql::Row;
use sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use framework::orm::{get_i64, get_str};
use siteconfig::SiteConfigStore;
use crate::view::{arg_bool, arg_int, arg_str, versioned_link, Customised, ReqState};
use framework::control::{absolute_url, join_links};
use framework::view::parsers::shortcode_parser::{attr, php_numeric, Attrs, ShortcodeHandlers, ShortcodeParser};
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value, ViewData};

/// The PHP class name of SiteTree.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTree";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("SiteTree"),
    db: &[
        ("Title", "Varchar(255)"),
        ("URLSegment", "Varchar(255)"),
        ("MenuTitle", "Varchar(100)"),
        ("Content", "HTMLText"),
        ("MetaDescription", "Text"),
        ("ExtraMeta", "HTMLFragment(['whitelist' => ['meta', 'link']])"),
        ("ShowInMenus", "Boolean"),
        ("ShowInSearch", "Boolean"),
        ("Sort", "Int"),
        ("HasBrokenFile", "Boolean"),
        ("HasBrokenLink", "Boolean"),
        ("ReportClass", "Varchar"),
    ],
    has_one: &[],
    has_many: &[
        ("VirtualPages", "SilverStripe\\CMS\\Model\\VirtualPage.CopyContentFrom"),
        ("BackLinks", "SilverStripe\\CMS\\Model\\SiteTreeLink.Linked"),
    ],
    defaults: &[("ShowInMenus", Lit::Int(1)), ("ShowInSearch", Lit::Int(1))],
    extensions: &[
        framework::orm::hierarchy::hierarchy::CLASS,
        versioned::versioned::CLASS,
        framework::security::inherited_permissions_extension::CLASS,
        "SilverStripe\\Admin\\CMSEditLinkExtension",
        // DataObject extensions of linktracking.yml / filetracking.yml (they only act on HTMLText fields)
        super::site_tree_link_tracking::CLASS,
        assets::shortcodes::file_link_tracking::CLASS,
    ],
    cascade_deletes: &["VirtualPages"],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// SiteTree.nested_urls
pub const NESTED_URLS: bool = true;
/// SiteTree.enforce_strict_hierarchy
pub const ENFORCE_STRICT_HIERARCHY: bool = true;
/// SiteTree.fields_ignored_by_versioning
pub const FIELDS_IGNORED_BY_VERSIONING: &[&str] = &["HasBrokenFile", "HasBrokenLink"];

/// i18n_singular_name() of the page classes (en_US)
pub fn i18n_singular_name(class: &str) -> &'static str {
    match class {
        "SilverStripe\\ErrorPage\\ErrorPage" => "Error Page",
        "SilverStripe\\CMS\\Model\\RedirectorPage" => "Redirector Page",
        "SilverStripe\\CMS\\Model\\VirtualPage" => "Virtual Page",
        _ => "Page",
    }
}

/// Director.rules of this site (SiteTree::getExcludedURLSegments builds from their first segment)
const DIRECTOR_RULES: &[&str] = &[
    "",
    "Security//$Action/$ID/$OtherID",
    "CMSSecurity//$Action/$ID/$OtherID",
    "dev",
    "admin",
    "assets",
    "admin/cms",
    "loginsession//$ID",
    "$URLSegment//$Action/$ID/$OtherID",
];

/// Public methods of PageController / ErrorPageController (RequestHandler::hasAction falls back to
/// method_exists() when the controller has no allowed_actions of its own)
const PAGE_CONTROLLER_METHODS: &[&str] = &[
    "__call", "__construct", "__get", "__isset", "__set", "__tostring", "absolutelink", "add_extension", "allmethodnames",
    "allowedactions", "can", "castinghelper", "checkaccessaction", "childrenof", "config", "contentlocale", "create",
    "cssclasses", "curr", "customise", "data", "debug", "defaultaction", "definemethods", "doinit", "exists", "extend",
    "flushcache", "fortemplate", "get_extensions", "get_extra_config_sources", "get_template_global_variables", "getaction",
    "getbackurl", "getcustomisedobj", "getdynamicdata", "getextensioninstance", "getextensioninstances", "getfailover",
    "getfield", "getmenu", "getreferer", "getrequest", "getrequiresudomode", "getresponse", "getreturnreferer",
    "getstatusflagmarkup", "getstatusflags", "geturlparams", "getviewer", "getviewertemplates", "handlerequest",
    "has_extension", "hasaction", "hasactiontemplate", "hasdynamicdata", "hasextension", "hasfield", "hasmethod", "hasvalue",
    "httperror", "invokewithextensions", "join_links", "link", "loginform", "me", "normalisetrailingslash", "obj",
    "objcacheclear", "objcacheget", "objcacheset", "page", "popcurrent", "project", "pushcurrent", "redirect", "redirectback",
    "redirectedto", "remove_extension", "removeaction", "render", "renderwith", "setcustomisedobj", "setdynamicdata",
    "setfailover", "setfield", "setrequest", "setresponse", "seturlparams", "silverstripenavigator", "singleton",
    "siteconfig", "uninherited",
];

/// ModelAsController::controller_for($parent)->hasAction($action)
fn parent_controller_has_action(parent_class: &str, action: &str) -> bool {
    if action == "index" {
        return true;
    }
    let action = action.to_lowercase();
    let mut allowed = vec!["handleaction", "handleindex", "loginform"];
    // allowed_actions of the controller class itself (uninherited): empty → method_exists() fallback
    let method_fallback = match parent_class {
        "Page" | "SilverStripe\\ErrorPage\\ErrorPage" => true,
        "SilverStripe\\CMS\\Model\\RedirectorPage" => {
            allowed.push("index");
            false
        }
        _ => false,
    };
    if allowed.contains(&action.as_str()) {
        return true;
    }
    method_fallback && !["run", "doinit"].contains(&action.as_str()) && PAGE_CONTROLLER_METHODS.contains(&action.as_str())
}

/// SiteTree::getExcludedURLSegments(): Director rules and the folders of public/
fn excluded_url_segments(ds: &DataStore) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for pattern in DIRECTOR_RULES {
        let first = pattern.split('/').next().unwrap_or("");
        if !first.contains('$') {
            out.push(first.to_lowercase());
        }
    }
    let mut dirs: Vec<String> = std::fs::read_dir(ds.base_path.join("public"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .filter(|n| !n.starts_with('.'))
        .collect();
    dirs.sort();
    out.extend(dirs.into_iter().map(|d| d.to_lowercase()));
    out
}


fn url_filter(s: &str) -> String {
    URLSegmentFilter::default().filter(s)
}

/// hasURLSegment(): not false, null or ''
fn has_url_segment(obj: &DataObject) -> bool {
    !matches!(obj.get_field("URLSegment"), PhpValue::Null | PhpValue::Bool(false)) && obj.get_field("URLSegment") != PhpValue::Str(String::new())
}

impl SiteTree {
    /// generateURLSegment()
    pub fn generate_url_segment(obj: &DataObject, title: &str) -> String {
        let filtered = url_filter(title);
        // Fallback to generic page name if path is empty (= no valid, convertible characters)
        if filtered.is_empty() || filtered == "-" || filtered == "-1" {
            return format!("page-{}", obj.get_str("ID"));
        }
        filtered
    }

    /// getDefaultUrlSegment()
    fn default_url_segment(obj: &DataObject) -> String {
        Self::generate_url_segment(obj, &format!("New {}", i18n_singular_name(obj.class())))
    }

    /// validURLSegment()
    pub fn valid_url_segment(ds: &DataStore, obj: &DataObject) -> Result<bool, OrmError> {
        let segment = obj.get_str("URLSegment");
        let parent_id = obj.get_field("ParentID");
        if NESTED_URLS && parent_id.truthy() {
            // Guard against url segments for sub-pages
            let parent = obj.get_component(ds, "Parent")?;
            let parent_class = parent.as_ref().map(|p| p.class().to_string()).unwrap_or_else(|| CLASS.to_string());
            if !segment.is_empty() && parent_controller_has_action(&parent_class, &segment) {
                return Ok(false);
            }
        } else if excluded_url_segments(ds).contains(&segment.to_lowercase()) {
            // Guard against url segments for the base page
            return Ok(false);
        }
        // Check for clashing pages by url, id, and parent
        let mut source = DataList::create(CLASS).filter("URLSegment", obj.get_field("URLSegment"));
        if obj.get_field("ID").truthy() {
            source = source.exclude("ID", obj.get_field("ID"));
        }
        if NESTED_URLS {
            source = source.filter("ParentID", if parent_id.truthy() { parent_id } else { PhpValue::Int(0) });
        }
        Ok(source.count(ds)? == 0)
    }

    /// sanitiseExtraMeta(): drop on* and accesskey attributes
    fn sanitise_extra_meta(ds: &DataStore, obj: &mut DataObject) {
        let mut html = HtmlValue::new(&obj.get_str("ExtraMeta"));
        let elements: Vec<NodeId> = html.dom.descendants(DOCUMENT).into_iter().filter(|&n| html.dom.is_element(n)).collect();
        for el in elements {
            if let NodeData::Element { attrs, .. } = &mut html.dom.nodes[el].data {
                attrs.retain(|(k, _)| !(k.starts_with("on") || k == "accesskey"));
            }
        }
        obj.set(ds, "ExtraMeta", PhpValue::Str(html.get_content()));
    }

    /// getChangedFields(true, $level): keys of the changed database fields
    fn changed_db_fields(obj: &DataObject, level: u8) -> Vec<String> {
        let specs = DataObjectSchema::field_specs(obj.class());
        obj.get_changed_fields(level).into_iter().map(|(k, _)| k).filter(|k| specs.iter().any(|(n, _)| n == k)).collect()
    }

    /// BackLinkTracking(): the records whose content links to this page (by their ParentClass)
    fn back_link_tracking(ds: &DataStore, obj: &DataObject) -> Result<Vec<DataObject>, OrmError> {
        let link_table = DataObjectSchema::table_name(super::site_tree_link::CLASS);
        let id = PhpValue::Int(obj.id());
        let classes = ds.prepared(
            &format!("SELECT DISTINCT \"ParentClass\" FROM \"{link_table}\" WHERE (\"LinkedID\" = ?) AND (\"ParentClass\" IS NOT NULL)"),
            &[id.clone()],
        )?;
        let mut out = vec![];
        for row in classes {
            let Some((_, pc)) = row.into_iter().next() else { continue };
            let pc = pc.to_php_string();
            // DataObject classes not ported to the Rust ORM yet can't be loaded
            if DataObjectSchema::spec(&pc).is_none() {
                continue;
            }
            let ids = ds.prepared(
                &format!("SELECT DISTINCT \"ParentID\" FROM \"{link_table}\" WHERE (\"LinkedID\" = ?) AND (\"ParentClass\" = ?)"),
                &[id.clone(), PhpValue::Str(pc.clone())],
            )?;
            let mut pages = vec![];
            for r in ids {
                if let Some((_, pid)) = r.into_iter().next() {
                    if let Some(p) = DataList::create(&pc).by_id(ds, pid.to_int())? {
                        pages.push(p);
                    }
                }
            }
            pages.sort_by_key(|p| p.get_field("Sort").to_int());
            out.extend(pages);
        }
        Ok(out)
    }

    /// DependentPages(): content links, virtual pages, internal redirector pages
    fn dependent_pages(ds: &DataStore, obj: &DataObject) -> Result<Vec<DataObject>, OrmError> {
        if !obj.is_in_db() {
            return Ok(vec![]);
        }
        let mut items = Self::back_link_tracking(ds, obj)?;
        // VirtualPages(): the relation list keeps the Versioned mode of the record (a batch action loads
        // pages with get_including_deleted, so archived virtual pages are included)
        if framework::orm::many_many_through_list::is_latest_versions(obj) {
            items.extend(versioned::versioned::get_including_deleted_where(
                ds,
                super::virtual_page::CLASS,
                "\"VirtualPage_Versions\".\"CopyContentFromID\" = ?",
                vec![PhpValue::Int(obj.id())],
                Some("Sort"),
            )?);
        } else {
            items.extend(
                DataList::create(super::virtual_page::CLASS)
                    .filter("CopyContentFromID", PhpValue::Int(obj.id()))
                    .sort("Sort", "ASC")
                    .to_vec(ds)?,
            );
        }
        items.extend(
            DataList::create(super::redirector_page::CLASS)
                .filter("RedirectionType", PhpValue::Str("Internal".into()))
                .filter("LinkToID", PhpValue::Int(obj.id()))
                .sort("Sort", "ASC")
                .to_vec(ds)?,
        );
        Ok(items)
    }

    /// updateDependentPages(): pages depending on this one re-sync their link tracking
    fn update_dependent_pages(ds: &DataStore, obj: &DataObject) -> Result<(), OrmError> {
        // Skip live stage
        if ds.get_stage() == Stage::Live {
            return Ok(());
        }
        for mut page in Self::dependent_pages(ds, obj)? {
            assets::shortcodes::file_link_tracking::sync_link_tracking(ds, &mut page)?;
            if page.is_changed(None, CHANGE_STRICT) {
                page.write(ds)?;
            }
        }
        Ok(())
    }
}

impl SiteTree {
    /// isParentArchived(): the parent's latest version is not on draft
    fn is_parent_archived(ds: &DataStore, obj: &DataObject) -> Result<bool, OrmError> {
        let parent_id = obj.get_field("ParentID").to_int();
        if parent_id == 0 {
            return Ok(false);
        }
        let parent = versioned::versioned::get_latest_version(ds, CLASS, parent_id)?;
        Ok(match parent {
            None => true,
            Some(p) => versioned::versioned::get_versionnumber_by_stage(ds, CLASS, Stage::Draft, p.id())?.is_none(),
        })
    }

    /// doRestoreToStage(): restore the record (its latest version) to draft, to the root when its parent is
    /// archived; returns the draft record
    pub fn do_restore_to_stage(ds: &DataStore, obj: &mut DataObject) -> Result<Option<DataObject>, OrmError> {
        obj.invoke_with_extensions(ds, "onBeforeRestoreToStage")?;
        // Ensure that the parent page is restored, otherwise restore to root
        if Self::is_parent_archived(ds, obj)? {
            obj.set(ds, "ParentID", PhpValue::Int(0));
        }
        // Restore
        versioned::versioned::write_to_stage(ds, obj, Stage::Draft)?;
        // Need to update pages linking to this one as no longer broken
        let result = versioned::versioned::get_by_stage(CLASS, Stage::Draft).by_id(ds, obj.id())?;
        if let Some(r) = &result {
            Self::update_dependent_pages(ds, r)?;
        }
        obj.invoke_with_extensions(ds, "onAfterRestoreToStage")?;
        Ok(result)
    }

    /// DataObject::duplicate(): a written copy (SiteTree::onBeforeDuplicate() sets Sort 0, so
    /// onBeforeWrite() puts it after its siblings; Versioned starts it at version 0). The relations
    /// duplicated are cascade_duplicates (InheritedPermissionsExtension: the viewer / editor groups
    /// and members)
    pub fn duplicate(ds: &DataStore, source: &DataObject) -> Result<DataObject, OrmError> {
        source.duplicate(ds, true, None)
    }

    /// Hierarchy::duplicateWithChildren()
    pub fn duplicate_with_children(ds: &DataStore, source: &DataObject) -> Result<DataObject, OrmError> {
        framework::orm::hierarchy::hierarchy::Hierarchy::duplicate_with_children(ds, source)
    }
}

impl DataObjectHooks for SiteTree {
    /// SiteTree::singular_name(): `base_singular_name` for SiteTree and Page themselves
    fn singular_name(&self, class: &str) -> Option<String> {
        [CLASS, "Page"].contains(&class).then(|| framework::core::config::config::Config::for_class(class).get_string("base_singular_name").unwrap_or_default())
    }
    /// SiteTree::plural_name(): `base_plural_name` for SiteTree and Page themselves
    fn plural_name(&self, class: &str) -> Option<String> {
        [CLASS, "Page"].contains(&class).then(|| framework::core::config::config::Config::for_class(class).get_string("base_plural_name").unwrap_or_default())
    }
    /// SiteTree::getMenuTitle(): the MenuTitle field, else the Title
    fn getter(&self, _ds: &DataStore, obj: &DataObject, name: &str) -> Option<PhpValue> {
        if name != "menutitle" {
            return None;
        }
        let value = obj.get_field("MenuTitle");
        Some(if value.truthy() { value } else { obj.get_field("Title") })
    }

    /// SiteTree::onBeforeDuplicate()
    fn on_before_duplicate(&self, _ds: &DataStore, clone: &mut DataObject, _original: &DataObject, _do_write: &mut bool, _relations: &mut Option<Vec<String>>) {
        clone.set_field("Sort", PhpValue::Int(0));
    }
    /// SiteTree.owned_by
    fn owned_by(&self) -> &'static [&'static str] {
        &["VirtualPages"]
    }
    /// SiteTree::requireDefaultRecords(): the default pages (Home, About Us, Contact Us)
    fn require_default_records(&self, ds: &DataStore, class: &str) -> Result<(), OrmError> {
        // SiteTree.create_default_pages
        if class != CLASS {
            return Ok(());
        }
        let page = |ds: &DataStore, title: &str, content: &str, sort: i64, segment: Option<&str>| -> Result<(), OrmError> {
            let mut p = DataObject::create(ds, "Page");
            p.set(ds, "Title", PhpValue::str(title));
            p.set(ds, "Content", PhpValue::str(content));
            if let Some(s) = segment {
                p.set(ds, "URLSegment", PhpValue::str(s));
            }
            p.set(ds, "Sort", PhpValue::Int(sort));
            p.write(ds)?;
            versioned::versioned::copy_version_to_stage(ds, &mut p, Stage::Draft, Stage::Live)?;
            Ok(())
        };
        // RootURLController.default_homepage_link
        let default_homepage = super::HOMEPAGE_LINK;
        // SiteTree::get_by_link()
        let home = DataList::create(CLASS)
            .filter("URLSegment", PhpValue::str(default_homepage))
            .filter("ParentID", PhpValue::Int(0))
            .first(ds)?;
        if home.is_none() {
            page(
                ds,
                "Home",
                "<p>Welcome to Silverstripe! This is the default homepage. You can edit this page by opening <a href=\"admin/\">the CMS</a>.</p><p>For comprehensive information on Silverstripe CMS, see the <a target=\"_blank\" href=\"http://docs.silverstripe.org\">developer documentation</a>.</p>",
                1,
                Some(default_homepage),
            )?;
            framework::orm::db::DB::alteration_message("Home page created", "created");
        }
        let table = DataObjectSchema::base_data_table(class);
        let count = ds
            .query(&format!("SELECT COUNT(*) FROM \"{table}\""))
            .map(|(rows, _)| rows.first().and_then(|r| r.first()).and_then(|(_, v)| v.as_int()).unwrap_or(0))
            .map_err(OrmError::db)?;
        if count == 1 {
            let content = "<p>You can fill this page out with your own content, or delete it and create your own pages.</p>";
            page(ds, "About Us", content, 2, None)?;
            framework::orm::db::DB::alteration_message("About Us page created", "created");
            page(ds, "Contact Us", content, 3, None)?;
            framework::orm::db::DB::alteration_message("Contact Us page created", "created");
        }
        Ok(())
    }

    fn default_sort_config(&self) -> Option<&'static str> {
        Some("\"Sort\"")
    }

    fn default_classname(&self) -> Option<&'static str> {
        Some("Page")
    }

    fn indexes(&self) -> &'static [(&'static str, framework::orm::data_object_schema::IndexConfig)] {
        &[("URLSegment", framework::orm::data_object_schema::IndexConfig::True)]
    }

    /// setMenuTitle(): a menu title equal to the title is stored as NULL
    fn set_property(&self, _ds: &DataStore, obj: &mut DataObject, name: &str, value: &PhpValue) -> bool {
        if name != "MenuTitle" {
            return false;
        }
        if value.loose_eq(&obj.get_field("Title")) {
            obj.set_field("MenuTitle", PhpValue::Null);
        } else {
            obj.set_field("MenuTitle", value.clone());
        }
        true
    }

    fn validate(&self, _ds: &DataStore, obj: &DataObject, result: &mut ValidationResult) {
        // Ensure ExtraMeta can be turned into valid HTML
        let meta = obj.get_field("ExtraMeta");
        if meta.truthy() && HtmlValue::new(&meta.to_php_string()).get_content().is_empty() {
            result.add_error("Custom Meta Tags does not contain valid HTML", TYPE_ERROR);
        }
    }

    fn on_before_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // If Sort hasn't been set, make this page come after it's siblings
        if !obj.get_field("Sort").truthy() {
            let parent_id = obj.get_field("ParentID");
            let parent_id = if parent_id.truthy() { parent_id } else { PhpValue::Int(0) };
            let table = obj.base_table();
            let rows = ds.prepared(&format!("SELECT MAX(\"Sort\") + 1 FROM \"{table}\" WHERE \"ParentID\" = ?"), &[parent_id])?;
            let sort = rows.into_iter().next().and_then(|r| r.into_iter().next()).map(|(_, v)| v).unwrap_or(PhpValue::Null);
            obj.set(ds, "Sort", sort);
        }
        // If there is no URLSegment set, generate one from Title
        let title = obj.get_field("Title");
        if title.truthy()
            && (!has_url_segment(obj) || obj.get_field("URLSegment") == PhpValue::Str(Self::default_url_segment(obj)))
        {
            let seg = Self::generate_url_segment(obj, &title.to_php_string());
            obj.set(ds, "URLSegment", PhpValue::Str(seg));
        } else if obj.is_changed(Some("URLSegment"), CHANGE_VALUE) {
            // Do a strict check on change level, to avoid double encoding caused by
            // bogus changes through forceChange()
            let seg = url_filter(&obj.get_str("URLSegment"));
            obj.set(ds, "URLSegment", PhpValue::Str(seg));
            // If after sanitising there is no URLSegment, give it a reasonable default
            if !has_url_segment(obj) {
                let seg = format!("page-{}", obj.get_str("ID"));
                obj.set(ds, "URLSegment", PhpValue::Str(seg));
            }
        }
        // need to set the default values of a page e.g."Untitled [Page type]"
        if obj.get_field("Title").is_empty() {
            let t = format!("Untitled {}", i18n_singular_name(obj.class()));
            obj.set(ds, "Title", PhpValue::Str(t));
        }
        // Ensure that this object has a non-conflicting URLSegment value.
        let mut count = 2;
        let suffix = regex::Regex::new(r"-[0-9]+$").unwrap();
        while !Self::valid_url_segment(ds, obj)? {
            let seg = format!("{}-{count}", suffix.replace(&obj.get_str("URLSegment"), ""));
            obj.set(ds, "URLSegment", PhpValue::Str(seg));
            count += 1;
        }
        // Check to see if we've only altered fields that shouldn't affect versioning
        let changed = Self::changed_db_fields(obj, CHANGE_VALUE);
        let one_changed = Self::changed_db_fields(obj, CHANGE_STRICT);
        if !one_changed.is_empty() && changed.iter().all(|f| FIELDS_IGNORED_BY_VERSIONING.contains(&f.as_str())) {
            versioned::versioned::set_next_write_without_version(obj, true);
        }
        Self::sanitise_extra_meta(ds, obj);
        // Flush cached [embed] shortcodes
        // Flush on both DRAFT and LIVE because VersionedCacheAdapter has separate caches for both
        let content = obj.get_str("Content");
        if !content.is_empty() && content != "0" {
            let parser = ShortcodeParser { handlers: &crate::model::site_tree_link_tracking_parser::Registered };
            if let Ok(backend) = framework::view::shortcodes::embed_shortcode_provider::cache(&ds.base_path.to_string_lossy()) {
                let backend: std::sync::Arc<dyn framework::core::cache::CacheInterface> = std::sync::Arc::from(backend);
                for stage in ["Stage.Stage", "Stage.Live"] {
                    let cache = versioned::caching::versioned_cache_adapter::create(Box::new(backend.clone()), Some(stage.to_string()));
                    framework::view::shortcodes::embed_shortcode_provider::flush_cached_shortcodes(&parser, &content, &cache);
                }
            }
        }
        Ok(())
    }

    fn on_before_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // If deleting this page, delete all its children.
        if obj.is_in_db() && ENFORCE_STRICT_HIERARCHY {
            // Hierarchy::AllChildren() = stageChildren(true) in the current stage
            let children = DataList::create(&obj.base_class())
                .filter("ParentID", PhpValue::Int(obj.id()))
                .exclude("ID", PhpValue::Int(obj.id()))
                .to_vec(ds)?;
            for mut child in children {
                child.delete(ds)?;
            }
        }
        Ok(())
    }

    fn on_after_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        Self::update_dependent_pages(ds, obj)
    }

    /// onAfterDelete(): updateDependentPages() before parent::onAfterDelete()
    fn extensions_after(&self, hook: &str) -> bool {
        hook == "onAfterDelete"
    }

    fn on_hook(&self, ds: &DataStore, obj: &mut DataObject, hook: &str) -> Result<(), OrmError> {
        if hook == "onAfterRevertToLive" {
            // Use an alias to get the updates made by $this->publish
            let Some(mut stage_self) = versioned::versioned::get_by_stage(CLASS, Stage::Draft).by_id(ds, obj.id())? else {
                return Ok(());
            };
            versioned::versioned::set_next_write_without_version(&mut stage_self, true);
            stage_self.write(ds)?;
            // Need to update pages linking to this one as no longer broken
            for mut page in Self::dependent_pages(ds, &stage_self)? {
                if versioned::versioned::versioned_of(page.class()).is_some() {
                    versioned::versioned::set_next_write_without_version(&mut page, true);
                    page.write(ds)?;
                }
            }
        }
        if hook == "onAfterPublish" {
            // Force live sort order to match stage sort order
            let base = obj.base_table();
            let live = format!("{base}_Live");
            let sql = format!(
                "UPDATE \"{live}\"\n            SET \"Sort\" = (SELECT \"{base}\".\"Sort\" FROM \"{base}\" WHERE \"{live}\".\"ID\" = \"{base}\".\"ID\")\n            WHERE EXISTS (SELECT \"{base}\".\"Sort\" FROM \"{base}\" WHERE \"{live}\".\"ID\" = \"{base}\".\"ID\") AND \"ParentID\" = ?"
            );
            ds.prepared_exec(&sql, &[obj.get_field("ParentID")])?;
        }
        Ok(())
    }

    fn method(&self, ds: &DataStore, obj: &mut DataObject, name: &str) -> Option<Result<(), OrmError>> {
        // syncLinkTracking(): extend('augmentSyncLinkTracking')
        (name == "syncLinkTracking").then(|| obj.extend(ds, "augmentSyncLinkTracking"))
    }
}

// ---------------------------------------------------------------------------------------------
// The records of the current stage
// ---------------------------------------------------------------------------------------------

/// RootURLController.default_homepage_link: the URLSegment of the homepage.
pub const HOMEPAGE_LINK: &str = "home";

/// A SiteTree (Page, ErrorPage, RedirectorPage, VirtualPage) record of the current stage. Its ORM
/// write side is the DataObjectHooks implementation (registered with `SINGLETON`).
#[derive(Debug, Clone)]
pub struct SiteTree {
    /// `ID`
    pub id: i64,
    /// `ClassName`
    pub class_name: String,
    /// `CanViewType`
    pub can_view_type: Option<String>,
    /// `Title`
    pub title: Option<String>,
    /// `URLSegment`
    pub url_segment: Option<String>,
    /// `MenuTitle`
    pub menu_title: Option<String>,
    /// `Content`
    pub content: Option<String>,
    /// `MetaDescription`
    pub meta_description: Option<String>,
    /// `ExtraMeta`
    pub extra_meta: Option<String>,
    /// `ShowInMenus`
    pub show_in_menus: bool,
    /// `ShowInSearch`
    pub show_in_search: bool,
    /// `Sort`
    pub sort: i64,
    /// `ParentID`
    pub parent_id: i64,
    /// `Version`
    pub version: i64,
    /// `ErrorCode` (ErrorPage)
    pub error_code: Option<i64>,
    /// `LastEdited`
    pub last_edited: Option<String>,
    /// `Created`
    pub created: Option<String>,
    // RedirectorPage
    /// `RedirectionType` (RedirectorPage)
    pub redirection_type: Option<String>,
    /// `ExternalURL` (RedirectorPage)
    pub external_url: Option<String>,
    /// `LinkToID` (RedirectorPage)
    pub link_to_id: i64,
    /// `LinkToFileID` (RedirectorPage)
    pub link_to_file_id: i64,
    // VirtualPage
    /// `CopyContentFromID` (VirtualPage)
    pub copy_content_from_id: i64,
    /// VirtualPage::CopyContentFrom() when it exists (fields are already virtualised)
    pub copy_source: Option<std::sync::Arc<SiteTree>>,
}

impl SiteTree {
    pub(crate) fn from_row(r: &Row) -> SiteTree {
        SiteTree {
            id: get_i64(r, "ID"),
            class_name: get_str(r, "ClassName").unwrap_or_else(|| "Page".into()),
            can_view_type: get_str(r, "CanViewType"),
            title: get_str(r, "Title"),
            url_segment: get_str(r, "URLSegment"),
            menu_title: get_str(r, "MenuTitle"),
            content: get_str(r, "Content"),
            meta_description: get_str(r, "MetaDescription"),
            extra_meta: get_str(r, "ExtraMeta"),
            show_in_menus: get_i64(r, "ShowInMenus") != 0,
            show_in_search: get_i64(r, "ShowInSearch") != 0,
            sort: get_i64(r, "Sort"),
            parent_id: get_i64(r, "ParentID"),
            version: get_i64(r, "Version"),
            error_code: r.get_opt::<Option<i64>, _>("ErrorCode").and_then(|x| x.ok()).flatten(),
            last_edited: get_str(r, "LastEdited"),
            created: get_str(r, "Created"),
            redirection_type: get_str(r, "RedirectionType"),
            external_url: get_str(r, "ExternalURL"),
            link_to_id: get_i64(r, "LinkToID"),
            link_to_file_id: get_i64(r, "LinkToFileID"),
            copy_content_from_id: get_i64(r, "CopyContentFromID"),
            copy_source: None,
        }
    }

    /// Whether the record is a RedirectorPage.
    pub fn is_redirector(&self) -> bool {
        self.class_name == "SilverStripe\\CMS\\Model\\RedirectorPage"
    }

    /// Whether the record is a VirtualPage.
    pub fn is_virtual(&self) -> bool {
        self.class_name == "SilverStripe\\CMS\\Model\\VirtualPage"
    }

    /// Class ancestry, most specific first (ClassInfo::ancestry reversed, up to SiteTree)
    pub fn ancestry(&self) -> Vec<&'static str> {
        // VirtualPage::getViewerTemplates() – take on the copied page's appearance
        if let Some(src) = &self.copy_source {
            return src.ancestry();
        }
        match self.class_name.as_str() {
            "SilverStripe\\ErrorPage\\ErrorPage" => {
                vec!["SilverStripe\\ErrorPage\\ErrorPage", "Page", "SilverStripe\\CMS\\Model\\SiteTree"]
            }
            "SilverStripe\\CMS\\Model\\RedirectorPage" => {
                vec!["SilverStripe\\CMS\\Model\\RedirectorPage", "Page", "SilverStripe\\CMS\\Model\\SiteTree"]
            }
            "SilverStripe\\CMS\\Model\\VirtualPage" => {
                vec!["SilverStripe\\CMS\\Model\\VirtualPage", "Page", "SilverStripe\\CMS\\Model\\SiteTree"]
            }
            "SilverStripe\\CMS\\Model\\SiteTree" => vec!["SilverStripe\\CMS\\Model\\SiteTree"],
            _ => vec!["Page", "SilverStripe\\CMS\\Model\\SiteTree"],
        }
    }

    /// SiteTree::getMenuTitle()
    pub fn menu_title(&self) -> Option<String> {
        match &self.menu_title {
            Some(m) if !m.is_empty() && m != "0" => Some(m.clone()),
            _ => self.title.clone(),
        }
    }

    /// Whether the record is the homepage (its URLSegment is `home`).
    pub fn is_home_page(&self) -> bool {
        self.url_segment.as_deref() == Some(HOMEPAGE_LINK)
    }
}

/// Base query of `SiteTree::get()` on the current stage (base table + subclass tables joined).
fn sitetree_query(sfx: &str) -> SelectStatement {
    let st = Alias::new(format!("SiteTree{sfx}"));
    let ep = Alias::new(format!("ErrorPage{sfx}"));
    let rp = Alias::new(format!("RedirectorPage{sfx}"));
    let vp = Alias::new(format!("VirtualPage{sfx}"));
    let id = || Alias::new("ID");
    Query::select()
        .column((st.clone(), sea_query::Asterisk))
        .column((ep.clone(), Alias::new("ErrorCode")))
        .columns([
            (rp.clone(), Alias::new("RedirectionType")),
            (rp.clone(), Alias::new("ExternalURL")),
            (rp.clone(), Alias::new("LinkToID")),
            (rp.clone(), Alias::new("LinkToFileID")),
        ])
        .column((vp.clone(), Alias::new("CopyContentFromID")))
        .from(st.clone())
        .left_join(ep.clone(), Expr::col((ep, id())).equals((st.clone(), id())))
        .left_join(rp.clone(), Expr::col((rp, id())).equals((st.clone(), id())))
        .left_join(vp.clone(), Expr::col((vp, id())).equals((st.clone(), id())))
        .order_by((st, Alias::new("Sort")), Order::Asc)
        .to_owned()
}

fn col(sfx: &str, name: &str) -> Expr {
    Expr::col((Alias::new(format!("SiteTree{sfx}")), Alias::new(name)))
}

/// Per-request SiteTree identity caches
#[derive(Default)]
struct SiteTreeCache {
    by_id: RefCell<HashMap<i64, Option<Rc<SiteTree>>>>,
    children: RefCell<HashMap<i64, Rc<Vec<Rc<SiteTree>>>>>,
}

/// SiteTree::get() rows → records (VirtualPage content copied), stored in the identity cache
fn fetch(store: &DataStore, q: &SelectStatement) -> Vec<Rc<SiteTree>> {
    let rows = store.rows(q);
    let recs: Vec<SiteTree> = rows.iter().map(SiteTree::from_row).collect();
    recs.into_iter()
        .map(|mut rec| {
            if rec.is_virtual() && rec.copy_content_from_id > 0 {
                if let Some(src) = store.page_by_id(rec.copy_content_from_id) {
                    if !src.is_virtual() {
                        super::virtual_page::VirtualPage::virtualise(&mut rec, &src);
                    }
                }
            }
            let rec = Rc::new(rec);
            store.cache::<SiteTreeCache>().by_id.borrow_mut().insert(rec.id, Some(rec.clone()));
            rec
        })
        .collect()
}

/// SiteTree queries on the request's DataStore
pub trait SiteTreeStore {
    /// `Versioned::get_latest_version(SiteTree::class, $id)`
    fn latest_version(&self, id: i64) -> Option<Rc<SiteTree>>;
    /// The page with the ID on the current stage.
    fn page_by_id(&self, id: i64) -> Option<Rc<SiteTree>>;
    /// `SiteTree::get()->filter(['URLSegment' => $seg, 'ParentID' => $parent])->first()`
    fn page_by_segment(&self, seg: &str, parent_id: i64) -> Option<Rc<SiteTree>>;
    /// Like `page_by_segment`, with no ParentID filter when `parent_id` is None.
    fn page_by_segment_any(&self, seg: &str, parent_id: Option<i64>) -> Option<Rc<SiteTree>>;
    /// OldPageRedirector: the latest published version with this URLSegment.
    fn old_page(&self, seg: &str, parent_id: Option<i64>) -> Option<Rc<SiteTree>>;
    /// `Versioned::get_by_stage(SiteTree::class, $stage)->byID($id)`
    fn page_in_stage(&self, id: i64, stage: Stage) -> Option<Rc<SiteTree>>;
    /// `SiteTree::get()->where($cond)->first()` on the current stage.
    fn page_where(&self, cond: Expr) -> Option<Rc<SiteTree>>;
    /// The top-level pages shown in menus.
    fn menu_root(&self) -> Vec<Rc<SiteTree>>;
    /// `Hierarchy::stageChildren(false)`: the children shown in menus.
    fn children(&self, id: i64) -> Rc<Vec<Rc<SiteTree>>>;
    /// SiteTree::canView() for the current member.
    fn can_view(&self, page: &SiteTree) -> bool;
}

impl SiteTreeStore for DataStore {
    /// `Versioned::get_latest_version(SiteTree::class, $id)` – latest row of SiteTree_Versions
    fn latest_version(&self, id: i64) -> Option<Rc<SiteTree>> {
        let v = Alias::new("SiteTree_Versions");
        let q = Query::select()
            .column((v.clone(), sea_query::Asterisk))
            .from(v.clone())
            .and_where(Expr::col((v.clone(), Alias::new("RecordID"))).eq(id))
            // the latest_versions mode excludes the deleted versions
            .and_where(Expr::col((v.clone(), Alias::new("WasDeleted"))).eq(0))
            .order_by((v, Alias::new("Version")), Order::Desc)
            .limit(1)
            .to_owned();
        let rows = self.rows(&q);
        let r = rows.first()?;
        let mut rec = SiteTree::from_row(r);
        rec.id = get_i64(r, "RecordID");
        Some(Rc::new(rec))
    }


    fn page_by_id(&self, id: i64) -> Option<Rc<SiteTree>> {
        if id <= 0 {
            return None;
        }
        if let Some(p) = self.cache::<SiteTreeCache>().by_id.borrow().get(&id) {
            return p.clone();
        }
        let q = sitetree_query(self.stage.suffix()).and_where(col(self.stage.suffix(), "ID").eq(id)).limit(1).to_owned();
        let r = fetch(self, &q).into_iter().next();
        self.cache::<SiteTreeCache>().by_id.borrow_mut().insert(id, r.clone());
        r
    }

    /// `SiteTree::get()->filter(['URLSegment' => $seg, 'ParentID' => $parent])->first()`
    fn page_by_segment(&self, seg: &str, parent_id: i64) -> Option<Rc<SiteTree>> {
        let q = sitetree_query(self.stage.suffix())
            .and_where(col(self.stage.suffix(), "URLSegment").eq(seg))
            .and_where(col(self.stage.suffix(), "ParentID").eq(parent_id))
            .limit(1)
            .to_owned();
        fetch(self, &q).into_iter().next()
    }

    /// `SiteTree::get()->filter(['URLSegment' => $seg (, 'ParentID' => $parent)])->first()`
    fn page_by_segment_any(&self, seg: &str, parent_id: Option<i64>) -> Option<Rc<SiteTree>> {
        let mut q = sitetree_query(self.stage.suffix()).and_where(col(self.stage.suffix(), "URLSegment").eq(seg)).limit(1).to_owned();
        if let Some(pid) = parent_id {
            q.and_where(col(self.stage.suffix(), "ParentID").eq(pid));
        }
        fetch(self, &q).into_iter().next()
    }

    /// OldPageRedirector: latest published version with this URLSegment (Versioned.mode = all_versions)
    fn old_page(&self, seg: &str, parent_id: Option<i64>) -> Option<Rc<SiteTree>> {
        let v = Alias::new("SiteTree_Versions");
        let mut q = Query::select()
            .column((v.clone(), sea_query::Asterisk))
            .from(v.clone())
            .and_where(Expr::col((v.clone(), Alias::new("URLSegment"))).eq(seg))
            .and_where(Expr::col((v.clone(), Alias::new("WasPublished"))).eq(1))
            .order_by((v.clone(), Alias::new("LastEdited")), Order::Desc)
            .limit(1)
            .to_owned();
        if let Some(pid) = parent_id {
            q.and_where(Expr::col((v, Alias::new("ParentID"))).eq(pid));
        }
        // the version record (Versioned.mode = all_versions): ID is the record's
        self.rows(&q).first().map(|r| {
            let mut rec = SiteTree::from_row(r);
            rec.id = get_i64(r, "RecordID");
            Rc::new(rec)
        })
    }

    /// `Versioned::get_by_stage(SiteTree::class, $stage)->byID($id)` (uncached)
    fn page_in_stage(&self, id: i64, stage: Stage) -> Option<Rc<SiteTree>> {
        let sfx = stage.suffix();
        let q = sitetree_query(sfx).and_where(col(sfx, "ID").eq(id)).limit(1).to_owned();
        let rows = self.rows(&q);
        rows.first().map(|r| Rc::new(SiteTree::from_row(r)))
    }

    /// `SiteTree::get()->where($cond)->first()` on the current stage (subclass tables joined)
    fn page_where(&self, cond: Expr) -> Option<Rc<SiteTree>> {
        let q = sitetree_query(self.stage.suffix()).and_where(cond).limit(1).to_owned();
        fetch(self, &q).into_iter().next()
    }

    /// `SiteTree::get()->filter(['ShowInMenus' => 1, 'ParentID' => 0])`
    fn menu_root(&self) -> Vec<Rc<SiteTree>> {
        let q = sitetree_query(self.stage.suffix())
            .and_where(col(self.stage.suffix(), "ShowInMenus").eq(1))
            .and_where(col(self.stage.suffix(), "ParentID").eq(0))
            .to_owned();
        fetch(self, &q)
    }

    /// Hierarchy::stageChildren(false) – ShowInMenus children (not yet canView-filtered)
    fn children(&self, id: i64) -> Rc<Vec<Rc<SiteTree>>> {
        if let Some(c) = self.cache::<SiteTreeCache>().children.borrow().get(&id) {
            return c.clone();
        }
        let q = sitetree_query(self.stage.suffix())
            .and_where(col(self.stage.suffix(), "ParentID").eq(id))
            .and_where(Expr::cust(format!("`SiteTree{0}`.`ParentID` <> `SiteTree{0}`.`ID`", self.stage.suffix())))
            .and_where(col(self.stage.suffix(), "ShowInMenus").eq(1))
            .to_owned();
        let c = Rc::new(fetch(self, &q));
        self.cache::<SiteTreeCache>().children.borrow_mut().insert(id, c.clone());
        c
    }

    /// SiteTree::canView() for the current member
    fn can_view(&self, page: &SiteTree) -> bool {
        if self.viewer.as_ref().is_some_and(|m| m.has_permission(&["ADMIN", "SITETREE_VIEW_ALL"])) {
            return true;
        }
        match page.can_view_type.as_deref().unwrap_or("") {
            "" | "Anyone" => true,
            "Inherit" => {
                if page.parent_id > 0 {
                    match self.page_by_id(page.parent_id) {
                        Some(p) => self.can_view(&p),
                        None => false,
                    }
                } else {
                    self.can_view_pages()
                }
            }
            ty => self.can_view_type(ty, "SiteTree", "SiteTreeID", page.id),
        }
    }
}

/// singleton(SiteTree): the DataObjectHooks instance registered with the ORM
pub static SINGLETON: SiteTree = SiteTree {
    id: 0,
    class_name: String::new(),
    can_view_type: None,
    title: None,
    url_segment: None,
    menu_title: None,
    content: None,
    meta_description: None,
    extra_meta: None,
    show_in_menus: false,
    show_in_search: false,
    sort: 0,
    parent_id: 0,
    version: 0,
    error_code: None,
    last_edited: None,
    created: None,
    redirection_type: None,
    external_url: None,
    link_to_id: 0,
    link_to_file_id: 0,
    copy_content_from_id: 0,
    copy_source: None,
};

// ---------------------------------------------------------------------------------------------
// SiteTree
// ---------------------------------------------------------------------------------------------

/// A page (SiteTree record) as template data.
pub struct PageData {
    /// The record.
    pub rec: Rc<SiteTree>,
    /// The request state.
    pub st: Rc<ReqState>,
}

impl PageData {
    /// The record as a template value.
    pub fn value(rec: Rc<SiteTree>, st: &Rc<ReqState>) -> Value {
        Value::Obj(Rc::new(PageData { rec, st: st.clone() }))
    }

    fn parent(&self) -> Option<Rc<SiteTree>> {
        self.st.store.page_by_id(self.rec.parent_id)
    }

    /// SiteTree::RelativeLink()
    pub fn relative_link(st: &DataStore, rec: &SiteTree, action: Option<&str>) -> String {
        let seg = rec.url_segment.clone().unwrap_or_default();
        let base = if rec.parent_id > 0 {
            match st.page_by_id(rec.parent_id) {
                Some(p) => Some(Self::relative_link(st, &p, Some(&seg))),
                None => None,
            }
        } else if action.is_none() && seg == HOMEPAGE_LINK {
            None
        } else {
            Some(seg)
        };
        join_links(&[base.as_deref().unwrap_or(""), action.unwrap_or("")])
    }

    /// SiteTree::Link() (RedirectorPage::Link() returns the redirection target)
    pub fn link(st: &DataStore, rec: &SiteTree, action: Option<&str>) -> String {
        if rec.is_redirector() {
            if let Some(l) = crate::model::redirector_page::RedirectorPage::redirection_link(st, rec) {
                return l;
            }
        }
        Self::regular_link(st, rec, action)
    }

    /// SiteTree::Link() without RedirectorPage override
    pub fn regular_link(st: &DataStore, rec: &SiteTree, action: Option<&str>) -> String {
        let rel = Self::relative_link(st, rec, action);
        let l = join_links(&["/", &rel]);
        let l = if l.is_empty() { "/".into() } else { l };
        versioned_link(st, l)
    }

    fn is_current(&self) -> bool {
        self.st.current.id == self.rec.id
    }

    fn ancestor_ids(&self, of: &SiteTree) -> Vec<i64> {
        let mut out = vec![];
        let mut pid = of.parent_id;
        while pid > 0 {
            match self.st.store.page_by_id(pid) {
                Some(p) => {
                    out.push(p.id);
                    pid = p.parent_id;
                }
                None => break,
            }
        }
        out
    }

    fn is_section(&self) -> bool {
        self.is_current() || self.ancestor_ids(&self.st.current).contains(&self.rec.id)
    }

    fn linking_mode(&self) -> &'static str {
        if self.is_current() {
            "current"
        } else if self.is_section() {
            "section"
        } else {
            "link"
        }
    }

    fn children(&self) -> Value {
        let kids = self.st.store.children(self.rec.id);
        let list: Vec<Value> = kids
            .iter()
            .filter(|k| self.st.store.can_view(k))
            .map(|k| PageData::value(k.clone(), &self.st))
            .collect();
        Value::List(Rc::new(list))
    }

    fn page_level(&self) -> i64 {
        if self.rec.parent_id > 0 {
            match self.parent() {
                Some(p) => 1 + PageData { rec: p, st: self.st.clone() }.page_level(),
                None => 2,
            }
        } else {
            1
        }
    }

    /// SiteTree::MetaTags()
    fn meta_tags(&self, include_title: bool, r: &Renderer) -> String {
        let mut tags = vec![];
        if include_title {
            tags.push(format!("<title>{}</title>", raw2xml(self.rec.title.as_deref().unwrap_or(""))));
        }
        if !self.st.generator.is_empty() {
            tags.push(format!("<meta name=\"generator\" content=\"{}\">", raw2xml(&self.st.generator)));
        }
        tags.push("<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\">".to_string());
        if let Some(d) = self.rec.meta_description.as_deref().filter(|d| !d.is_empty()) {
            tags.push(format!("<meta name=\"description\" content=\"{}\">", raw2xml(d)));
        }
        if self.rec.id > 0 && self.st.store.viewer.as_ref().is_some_and(|m| m.check(&["CMS_ACCESS_CMSMain"])) {
            tags.push(format!("<meta name=\"x-page-id\" content=\"{}\">", self.rec.id));
            tags.push(format!(
                "<meta name=\"x-cms-edit-link\" content=\"{}/admin/pages/edit/show/{}\">",
                raw2xml(&r.req.absolute_base_url()),
                self.rec.id
            ));
        }
        // VirtualPage::MetaComponents()
        if let Some(src) = &self.rec.copy_source {
            let href = absolute_url(&r.req.absolute_base_url(), &PageData::link(&self.st.store, src, None));
            tags.push(format!("<link rel=\"canonical\" href=\"{}\">", raw2xml(&href)));
        }
        let mut s = tags.join("\n");
        if let Some(extra) = self.rec.extra_meta.as_deref().filter(|d| !d.is_empty()) {
            s.push_str(extra);
        }
        s
    }

    /// SiteTree::getBreadcrumbItems()
    fn breadcrumb_items(&self, max_depth: i64, stop_at: Option<&str>, show_hidden: bool) -> Vec<Value> {
        let mut pages = vec![];
        let mut page = Some(self.rec.clone());
        while let Some(p) = page {
            // `$page->exists()`: a record in the database (the page holder of a Security page has ID < 0)
            if p.id <= 0 {
                break;
            }
            if max_depth > 0 && pages.len() as i64 >= max_depth {
                break;
            }
            if let Some(stop) = stop_at {
                if p.class_name == stop {
                    break;
                }
            }
            if show_hidden || p.show_in_menus || p.id == self.rec.id {
                pages.push(PageData::value(p.clone(), &self.st));
            }
            page = self.st.store.page_by_id(p.parent_id);
        }
        pages.reverse();
        pages
    }

    /// DBHTMLText::forTemplate() – shortcode processing
    fn content_html(&self, r: &Renderer) -> String {
        if self.rec.is_redirector() {
            // RedirectorPageController::getContent() – only reached when redirection failed
            return crate::model::redirector_page_controller::RedirectorPageController::get_content();
        }
        let c = self.rec.content.clone().unwrap_or_default();
        let handlers = Shortcodes { st: &self.st, r };
        ShortcodeParser { handlers: &handlers }.parse(&c)
    }
}

/// `Psr\SimpleCache\CacheInterface.EmbedShortcodeProvider` of the request: the CacheFactory (versioned's
/// ProxyCacheFactory) wraps the filesystem cache in the VersionedCacheAdapter of the reading mode
pub fn embed_shortcode_cache(r: &Renderer) -> Option<Box<dyn framework::core::cache::CacheInterface>> {
    let backend = framework::view::shortcodes::embed_shortcode_provider::cache(&r.engine.base_path.to_string_lossy()).ok()?;
    let mode = versioned::reading_mode::ReadingMode::from_query_string_str(r.req.query.as_deref().unwrap_or(""))
        .unwrap_or_else(|| versioned::versioned::DEFAULT_READING_MODE.to_string());
    Some(Box::new(versioned::caching::versioned_cache_adapter::create(backend, Some(mode))))
}

/// The default ShortcodeParser's registrations (framework, assets, cms `_config.php`)
pub struct Shortcodes<'a, 'b> {
    /// The request state.
    pub st: &'a Rc<ReqState>,
    /// The renderer.
    pub r: &'a Renderer<'b>,
}

impl ShortcodeHandlers for Shortcodes<'_, '_> {
    fn registered(&self, name: &str) -> bool {
        matches!(name, "embed" | "file_link" | "image" | "sitetree_link")
    }

    fn call(&self, parser: &ShortcodeParser, name: &str, attrs: &Attrs, content: &str) -> Option<String> {
        let store = &self.st.store;
        match name {
            // SiteTree::link_shortcode_handler()
            "sitetree_link" => {
                let id = attr(attrs, "id").and_then(php_numeric)? as i64;
                let page = store.page_by_id(id).or_else(|| store.latest_version(id))?;
                let link = raw2xml(&PageData::link(store, &page, None));
                if content.is_empty() || content == "0" {
                    Some(link)
                } else {
                    Some(format!("<a href=\"{link}\">{}</a>", parser.parse(content)))
                }
            }
            "file_link" => assets::shortcodes::file_link(parser, attrs, content, store, &self.r.engine.base_path, &|code| {
                // ErrorPageFileExtension::getErrorRecordFor()
                crate::extensions::error_page()?.error_record_for(code as u16, store).map(|p| PageData::link(store, &p, None))
            }),
            "image" => assets::shortcodes::image(attrs, self.st.clone(), self.r),
            // EmbedShortcodeProvider::handle_shortcode()
            "embed" => {
                let cache = embed_shortcode_cache(self.r);
                Some(framework::view::shortcodes::embed_shortcode_provider::handle_shortcode(attrs, content, self.r, cache.as_deref()))
            }
            _ => None,
        }
    }
}

impl ViewData for PageData {
    /// a template step: the database fields of the page only as they are spelled, unless the class has them as
    /// methods (ViewLayerData → DataObject::hasField())
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if !framework::orm::template_field_methods::template_finds_field(&self.rec.class_name, name, orig) {
            return None;
        }
        self.lookup(name, args, r)
    }

    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let rec = &self.rec;
        Some(match name {
            "id" => Value::Int(rec.id),
            "classname" => Value::text(rec.class_name.as_str()),
            // SiteTree.db: Title, MenuTitle, URLSegment are Varchar
            "title" => Value::opt_varchar(&rec.title),
            "menutitle" => Value::opt_varchar(&rec.menu_title()),
            "urlsegment" => Value::opt_varchar(&rec.url_segment),
            "content" => Value::html(self.content_html(r)),
            "metadescription" => Value::opt_text(&rec.meta_description),
            "extrameta" => Value::html(rec.extra_meta.clone().unwrap_or_default()),
            "showinmenus" => Value::Bool(rec.show_in_menus),
            "showinsearch" => Value::Bool(rec.show_in_search),
            "sort" => Value::Int(rec.sort),
            "parentid" => Value::Int(rec.parent_id),
            "version" => Value::Int(rec.version),
            "errorcode" => rec.error_code.map(Value::Int).unwrap_or(Value::Null),
            "lastedited" | "created" => {
                let s = if name == "created" { &rec.created } else { &rec.last_edited };
                match s.as_deref().and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok()) {
                    Some(d) => Value::Datetime(d),
                    None => Value::Null,
                }
            }
            "link" => Value::text(PageData::link(&self.st.store, rec, arg_str(args, 0, r).as_deref())),
            "relativelink" => Value::text(PageData::relative_link(&self.st.store, rec, arg_str(args, 0, r).as_deref())),
            "absolutelink" => Value::text(absolute_url(
                &r.req.absolute_base_url(),
                &PageData::link(&self.st.store, rec, arg_str(args, 0, r).as_deref()),
            )),
            "iscurrent" => Value::Bool(self.is_current()),
            "issection" => Value::Bool(self.is_section()),
            "linkingmode" => Value::text(self.linking_mode()),
            "linkorcurrent" => Value::text(if self.is_current() { "current" } else { "link" }),
            "linkorsection" => Value::text(if self.is_section() { "section" } else { "link" }),
            "ishomepage" => Value::Bool(rec.is_home_page()),
            "insection" => {
                let name = arg_str(args, 0, r).unwrap_or_default();
                let mut page = Some(self.st.current.clone());
                let mut found = false;
                while let Some(p) = page {
                    if p.url_segment.as_deref() == Some(name.as_str()) {
                        found = true;
                        break;
                    }
                    page = self.st.store.page_by_id(p.parent_id);
                }
                Value::Bool(found)
            }
            "children" => self.children(),
            "parent" => match self.parent() {
                Some(p) => PageData::value(p, &self.st),
                None => Value::Null,
            },
            "pagelevel" => Value::Int(self.page_level()),
            "level" => {
                let level = arg_int(args, 0, r, 1);
                let mut stack = vec![rec.clone()];
                let mut pid = rec.parent_id;
                while let Some(p) = self.st.store.page_by_id(pid) {
                    pid = p.parent_id;
                    stack.insert(0, p);
                }
                match stack.get(Ord::max(level - 1, 0) as usize) {
                    Some(p) if level >= 1 => PageData::value(p.clone(), &self.st),
                    _ => Value::Null,
                }
            }
            "metatags" => Value::html(self.meta_tags(arg_bool(args, 0, r, true), r)),
            "breadcrumbs" => {
                let max_depth = arg_int(args, 0, r, 20);
                let unlinked = arg_bool(args, 1, r, false);
                let stop_at = args.get(2).map(|a| a.raw(r)).filter(|s| !s.is_empty() && s != "0");
                let show_hidden = arg_bool(args, 3, r, false);
                let delimiter = arg_str(args, 4, r).unwrap_or_else(|| "&raquo;".into());
                let pages = self.breadcrumb_items(max_depth, stop_at.as_deref(), show_hidden);
                let mut fields = HashMap::new();
                fields.insert("pages".to_string(), Value::List(Rc::new(pages)));
                fields.insert("unlinked".to_string(), Value::Bool(unlinked));
                fields.insert("delimiter".to_string(), Value::text(delimiter));
                let item = Value::Obj(Rc::new(Customised {
                    base: PageData::value(rec.clone(), &self.st),
                    fields,
                }));
                match r.engine.find_template(&["BreadcrumbsTemplate"], None) {
                    Some(t) => Value::html(r.process(&t, item, HashMap::new())),
                    None => Value::Null,
                }
            }
            "exists" => Value::Bool(rec.id > 0),
            _ => return None,
        })
    }

    fn exists(&self) -> bool {
        self.rec.id > 0
    }
}

// ---------------------------------------------------------------------------------------------
// site_tree_cms_fields
// ---------------------------------------------------------------------------------------------

pub mod site_tree_cms_fields {
//! SiteTree::getCMSFields(), getCMSActions() and the record API of the CMS edit form (canView/canEdit/
//! canPublish …, CMSPreviewable) – part of SiteTree.php.
//!
//! The FormScaffolder is not ported: the scaffolded fields are those it creates for SiteTree's `db` with
//! `scaffold_cms_fields_settings` (ignoreFields / ignoreRelations) after the extensions' updateCMSFields()
//! (Versioned, SiteTreeLinkTracking, FileLinkTracking and InheritedPermissionsExtension leave no field of
//! their own on the main tab). The values are what Form::loadDataFrom($record) sets.
//!
//! The page classes register their scaffolded fields ([`register_scaffold_fields`]) and their getCMSFields()
//! callback ([`register_cms_fields`]).
//!
//! Not ported yet: the obsolete class warning.

use std::collections::HashMap;
use std::rc::Rc;

use admin::left_and_main::{EditFormRecord, LeftAndMain};
use admin::navigator::silver_stripe_navigator_item::NavigatorRecord;
use framework::array_data::ArrayData;
use framework::control::{absolute_url, join_links};
use framework::forms::composite_field::{self, CompositeField};
use framework::forms::field_list::FieldList;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc, FormFieldTrait};
use framework::forms::hidden_field::HiddenField;
use framework::forms::html_editor::html_editor_field::HTMLEditorField;
use framework::forms::literal_field::LiteralField;
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::text_field::TextField;
use framework::forms::textarea_field::TextareaField;
use framework::forms::toggle_composite_field::ToggleCompositeField;
use framework::orm::data_object::DataObject;
use framework::orm::Stage;
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::render::Renderer;
use framework::view::value::Value;
use framework::view::Engine;

use crate::batch_actions::{self, Can};
use crate::controllers::cms_main::{i18n_singular_name, SITE_TREE};
use crate::controllers::cms_main_tree::{self, TreePage};
pub use crate::controllers::cms_main_tree::RecordStage;
use crate::forms::site_tree_url_segment_field::SiteTreeURLSegmentField;
use crate::model::{SiteTree as PageRecord, SiteTreeStore, HOMEPAGE_LINK};
use crate::view::PageData;

/// The PHP class name of SiteTree.
pub const CLASS: &str = SITE_TREE;

/// A SiteTree record as the CMS edit form sees it (CMSMain::getRecord(): the draft record)
pub struct SiteTreeRecord {
    /// the record (draft stage)
    pub obj: DataObject,
    /// its tree record (versions, permissions)
    pub tree: Rc<TreePage>,
    /// the draft and live rows
    pub draft: Rc<PageRecord>,
    /// the live row (None when not published)
    pub live: Option<Rc<PageRecord>>,
    /// where CMSMain::getRecord() found the record
    pub record_stage: RecordStage,
    /// Director::absoluteBaseURL() without the trailing slash
    pub absolute_base: String,
    /// The current member.
    pub member: Option<Rc<Member>>,
    pub(crate) st: Rc<admin::AdminRequest>,
    /// a version record: its relations are read as of its LastEdited (Versioned::getInheritableQueryParams())
    pub archive_date: Option<String>,
}

/// Versioned::get_latest_version(SiteTree::class, $id) as a DataObject: the latest `_Versions` rows of the
/// record's class tables (RecordID as ID)
fn latest_version_object(store: &framework::orm::DataStore, id: i64) -> Option<DataObject> {
    use framework::orm::data_object_schema::DataObjectSchema;
    let base = store
        .prepared("SELECT \"ClassName\", \"Version\" FROM \"SiteTree_Versions\" WHERE \"RecordID\" = ? AND \"WasDeleted\" = 0 ORDER BY \"Version\" DESC LIMIT 1", &[PhpValue::Int(id)])
        .ok()?
        .into_iter()
        .next()?;
    let get = |k: &str| base.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
    let class = get("ClassName").to_php_string();
    let version = get("Version");
    let mut record: framework::orm::data_object::Record = vec![];
    for c in DataObjectSchema::ancestry(&class) {
        let fields = DataObjectSchema::database_fields_uninherited(&c);
        if fields.is_empty() {
            continue;
        }
        let table = format!("{}_Versions", DataObjectSchema::table_name(&c));
        let row = store
            .prepared(&format!("SELECT * FROM \"{table}\" WHERE \"RecordID\" = ? AND \"Version\" = ?"), &[PhpValue::Int(id), version.clone()])
            .ok()
            .and_then(|r| r.into_iter().next())
            .unwrap_or_default();
        for (f, _) in fields {
            if f == "ID" || record.iter().any(|(k, _)| *k == f) {
                continue;
            }
            let v = row.iter().find(|(k, _)| *k == f).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            record.push((f, v));
        }
    }
    record.push(("ID".into(), PhpValue::Int(id)));
    record.push(("RecordClassName".into(), PhpValue::Str(class.clone())));
    Some(DataObject::hydrated(&class, record))
}

/// The request's data store for the form fields that query it (FileHandleField)
pub struct AdminStore(pub Rc<admin::AdminRequest>);

impl framework::forms::file_handle_field::StoreHolder for AdminStore {
    fn store(&self) -> &framework::orm::DataStore {
        &self.0.store
    }
}

/// The getCMSFields() of a page class: its beforeUpdateCMSFields() callback
pub type CmsFieldsHook = fn(&SiteTreeRecord, &FieldList, &Engine);

static CMS_FIELDS_HOOKS: std::sync::RwLock<Vec<(&'static str, CmsFieldsHook)>> = std::sync::RwLock::new(Vec::new());

/// The FormScaffolder fields of a page class beyond SiteTree's: its `scaffold_cms_fields_settings`
/// ignoreFields (of the main tab) and the fields of its own `db` / `has_one` (appended to the main tab)
pub type ScaffoldHook = fn(&SiteTreeRecord, &Engine) -> (&'static [&'static str], Vec<FieldRc>);

static SCAFFOLD_HOOKS: std::sync::RwLock<Vec<(&'static str, ScaffoldHook)>> = std::sync::RwLock::new(Vec::new());

/// Register the scaffolded fields of a page class
pub fn register_scaffold_fields(class: &'static str, hook: ScaffoldHook) {
    let mut hooks = SCAFFOLD_HOOKS.write().unwrap();
    if !hooks.iter().any(|(c, _)| *c == class) {
        hooks.push((class, hook));
    }
}

/// Register the getCMSFields() callback of a page class
pub fn register_cms_fields(class: &'static str, hook: CmsFieldsHook) {
    let mut hooks = CMS_FIELDS_HOOKS.write().unwrap();
    if !hooks.iter().any(|(c, _)| *c == class) {
        hooks.push((class, hook));
    }
}

impl SiteTreeRecord {
    /// CMSMain::getRecord($id): `DataObject::get_by_id()` in the current (draft) stage, then the live record
    /// (deleted from draft), then the latest version (archived: Versioned::get_latest_version())
    pub fn load(c: &LeftAndMain, id: i64) -> Option<SiteTreeRecord> {
        let store = &c.st.store;
        let live = store.page_in_stage(id, Stage::Live);
        let (record_stage, obj, tree, draft) = match DataObject::get_by_id(store, SITE_TREE, id).ok().flatten() {
            Some(obj) => (RecordStage::Draft, obj, cms_main_tree::page(store, id)?, store.page_in_stage(id, Stage::Draft)?),
            None => match framework::orm::data_list::DataList::create(SITE_TREE).in_stage(Stage::Live).by_id(store, id).ok().flatten() {
                Some(obj) => (RecordStage::Live, obj, cms_main_tree::page_not_on_draft(store, id, true)?, live.clone()?),
                None => (RecordStage::Archived, latest_version_object(store, id)?, cms_main_tree::page_not_on_draft(store, id, false)?, store.latest_version(id)?),
            },
        };
        Some(SiteTreeRecord { obj, tree, draft, live, record_stage, absolute_base: c.st.req.absolute_base_url(), member: c.st.member.clone(), st: c.st.clone(), archive_date: None })
    }

    /// A version record (Versioned::get_version()): its values are the version's; the tree record (status,
    /// permissions) is the current draft one, or the version's when the record is archived
    pub fn from_version(st: &Rc<admin::AdminRequest>, obj: DataObject, version: Rc<PageRecord>) -> SiteTreeRecord {
        let store = &st.store;
        let id = obj.id();
        let live = store.page_in_stage(id, Stage::Live);
        // Versioned::isOnDraft() / isOnLiveOnly() / isArchived() of the record
        let on_draft = cms_main_tree::page(store, id);
        let record_stage = match (&on_draft, &live) {
            (Some(_), _) => RecordStage::Draft,
            (None, Some(_)) => RecordStage::Live,
            (None, None) => RecordStage::Archived,
        };
        let tree = on_draft.unwrap_or_else(|| {
            Rc::new(TreePage {
                id,
                parent_id: version.parent_id,
                class_name: version.class_name.clone(),
                title: version.title.clone(),
                menu_title: version.menu_title.clone(),
                url_segment: version.url_segment.clone(),
                show_in_menus: version.show_in_menus,
                has_broken_link: false,
                has_broken_file: false,
                version: version.version,
                live_version: None,
                can_view_type: version.can_view_type.clone(),
                can_edit_type: None,
                copy_content_from_id: version.copy_content_from_id,
                sort: 0,
                record_stage,
            })
        });
        let archive_date = Some(obj.get_field("LastEdited").to_php_string());
        SiteTreeRecord { obj, tree, draft: version, live, record_stage, absolute_base: st.req.absolute_base_url(), member: st.member.clone(), st: st.clone(), archive_date }
    }

    /// The record ID.
    pub fn id(&self) -> i64 {
        self.obj.id()
    }

    /// `get_class($record)`
    pub fn class_name(&self) -> String {
        self.obj.class().to_string()
    }

    fn member(&self) -> Option<&Member> {
        self.member.as_deref()
    }

    /// Versioned::isOnDraft()
    pub fn is_on_draft(&self) -> bool {
        self.record_stage == RecordStage::Draft
    }

    /// SiteTree::isParentArchived(): the parent's latest version is not on draft
    pub fn is_parent_archived(&self) -> bool {
        self.tree.parent_id != 0 && cms_main_tree::page(&self.st.store, self.tree.parent_id).is_none()
    }

    /// Versioned::isArchived(): neither on draft nor live
    pub fn is_archived(&self) -> bool {
        self.record_stage == RecordStage::Archived
    }

    /// Versioned::isPublished()
    pub fn is_published(&self) -> bool {
        self.live.is_some()
    }

    /// Versioned::stagesDiffer()
    pub fn stages_differ(&self) -> bool {
        self.tree.live_version != Some(self.tree.version)
    }

    /// SiteTree::isHomePage()
    pub fn is_home_page(&self) -> bool {
        self.obj.get_str("URLSegment") == HOMEPAGE_LINK
    }

    /// SiteTree::canView()
    pub fn can_view(&self) -> bool {
        self.st.store.can_view(&self.draft)
    }

    /// SiteTree::canEdit()
    pub fn can_edit(&self) -> bool {
        cms_main_tree::can_edit(&self.st.store, self.member(), &self.tree)
    }

    /// SiteTree::canPublish()
    pub fn can_publish(&self) -> bool {
        batch_actions::can(&self.st.store, self.member(), self.id(), Can::Publish)
    }

    /// Versioned::canUnpublish()
    pub fn can_unpublish(&self) -> bool {
        batch_actions::can(&self.st.store, self.member(), self.id(), Can::Unpublish)
    }

    /// SiteTree::canDelete()
    pub fn can_delete(&self) -> bool {
        batch_actions::can(&self.st.store, self.member(), self.id(), Can::Delete)
    }

    /// SiteTree::fieldLabels() (the labels the CMS fields use)
    pub fn field_label(e: &Engine, name: &str) -> String {
        let (key, default) = match name {
            "Title" => ("PAGETITLE", "Page name"),
            "MenuTitle" => ("MENUTITLE", "Navigation label"),
            "MetaDescription" => ("METADESC", "Meta Description"),
            "ExtraMeta" => ("METAEXTRA", "Custom Meta Tags"),
            "ClassName" => ("PAGETYPE", "Page type"),
            "ParentType" => ("PARENTTYPE", "Page location"),
            "ParentID" => ("PARENTID", "Parent page"),
            "ShowInMenus" => ("SHOWINMENUS", "Show in menus?"),
            "ShowInSearch" => ("SHOWINSEARCH", "Show in search?"),
            "ViewerGroups" => ("VIEWERGROUPS", "Viewer Groups"),
            "EditorGroups" => ("EDITORGROUPS", "Editor Groups"),
            "URLSegment" => ("URLSegment", "URL segment"),
            "Content" => ("Content", "Content"),
            "CanViewType" => ("Viewers", "Viewers Groups"),
            "CanEditType" => ("Editors", "Editors Groups"),
            "Comments" => ("Comments", "Comments"),
            "Visibility" => ("Visibility", "Visibility"),
            "LinkChangeNote" => ("LINKCHANGENOTE", "Changing this page's link will also affect the links of all child pages."),
            _ => return framework::forms::form_field::name_to_label(name),
        };
        e.translate(&format!("{CLASS}.{key}"), default)
    }

    /// SiteTree::AbsoluteLink() of a row: Director::absoluteURL($page->Link()) (the CMS reading mode adds no
    /// `?stage=`)
    fn absolute_link_of(&self, page: &PageRecord) -> String {
        match PageData::link(&self.st.store, page, None).replace("?stage=Stage", "") {
            l if l == "/" => self.absolute_base.clone(),
            l => absolute_url(&self.absolute_base, &l),
        }
    }

    /// AbsoluteLink() of an archived version (Versioned.mode latest_versions): its parents are their latest
    /// versions, archived ones included
    fn archived_absolute_link(&self) -> String {
        let store = &self.st.store;
        let mut rel = self.draft.url_segment.clone().unwrap_or_default();
        let mut parent_id = self.draft.parent_id;
        if parent_id == 0 && rel == HOMEPAGE_LINK {
            rel.clear();
        }
        let mut seen = 0;
        while parent_id > 0 && seen < 100 {
            let Some(p) = store.page_by_id(parent_id).or_else(|| store.latest_version(parent_id)) else { break };
            rel = join_links(&[p.url_segment.as_deref().unwrap_or(""), &rel]);
            parent_id = p.parent_id;
            seen += 1;
        }
        match join_links(&["/", &rel]) {
            l if l.is_empty() || l == "/" => self.absolute_base.clone(),
            l => absolute_url(&self.absolute_base, &l),
        }
    }

    /// SiteTree::getAbsoluteLiveLink(): the live record's AbsoluteLink() with `?stage=Live`
    pub fn get_absolute_live_link(&self, include_stage_equals_live: bool) -> Option<String> {
        let live = self.live.as_ref()?;
        let link = self.absolute_link_of(live);
        if !include_stage_equals_live {
            return Some(link);
        }
        // Controller::join_links() leaves an external link (RedirectorPage) as it is
        let host = self.absolute_base.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("").to_string();
        Some(framework::control::join_links_with(&[&link, "?stage=Live"], |u| framework::control::normalise_trailing_slash_site(u, &host)))
    }

    /// SiteTree::getDefaultUrlSegment()
    fn get_default_url_segment(&self, e: &Engine) -> String {
        let title = e.t("SilverStripe\\CMS\\Controllers\\CMSMain.NEWPAGE", "New {pagetype}", &[("pagetype", i18n_singular_name(e, &self.class_name()))]);
        crate::model::site_tree::SiteTree::generate_url_segment(&self.obj, &title)
    }

    /// DataObject::scaffoldFormFields(): the tabbed `db` fields of SiteTree (and Page) that are not ignored
    fn scaffold_form_fields(&self, e: &Engine) -> FieldList {
        let label = |n: &str| Some(PhpValue::Str(Self::field_label(e, n)));
        let mut main: Vec<FieldRc> = vec![
            rc(TextField::new("Title", label("Title"), PhpValue::Null, Some(255))),
            rc(TextField::new("URLSegment", label("URLSegment"), PhpValue::Null, Some(255))),
            rc(TextField::new("MenuTitle", label("MenuTitle"), PhpValue::Null, Some(100))),
            rc(HTMLEditorField::new("Content", label("Content"), PhpValue::Null, None)),
        ];
        // the page class's own fields
        let class_name = self.class_name();
        for (class, hook) in SCAFFOLD_HOOKS.read().unwrap().iter() {
            if *class == class_name {
                let (ignore, extra) = hook(self, e);
                main.retain(|f| !ignore.contains(&f.borrow().get_name().as_str()));
                main.extend(extra);
            }
        }
        FieldList::new(vec![rc(TabSet::new(
            "Root",
            None,
            vec![rc(Tab::new("Main", Some(&e.t("SilverStripe\\Forms\\FormScaffolder.TABMAIN", "Main", &[])), main))],
        ))])
    }

    /// SiteTree::getCMSFields()
    pub fn get_cms_fields(&self, e: &Engine) -> FieldList {
        let fields = self.scaffold_form_fields(e);
        // beforeUpdateCMSFields()
        let parent_link = if crate::model::site_tree::NESTED_URLS && self.draft.parent_id != 0 {
            self.st.store.page_by_id(self.draft.parent_id).map(|p| PageData::relative_link(&self.st.store, &p, Some("")))
        } else {
            None
        };
        let base_link = join_links(&[&format!("{}/", self.absolute_base), parent_link.as_deref().unwrap_or("")]);

        let mut urlsegment = SiteTreeURLSegmentField::new("URLSegment", Some(PhpValue::Str(Self::field_label(e, "URLSegment"))));
        urlsegment.set_url_prefix(&base_link);
        urlsegment.set_url_suffix("?stage=Stage");
        urlsegment.set_default_url(&self.get_default_url_segment(e));
        urlsegment.base_mut().add_extra_class(if self.is_home_page() { "homepage-warning" } else { "" });
        let mut help_text = if crate::model::site_tree::NESTED_URLS && cms_main_tree::num_children(&self.st.store, self.id()) > 0 {
            Self::field_label(e, "LinkChangeNote")
        } else {
            String::new()
        };
        // URLSegmentFilter.default_allow_multibyte is false
        help_text.push_str(&e.translate("SilverStripe\\CMS\\Forms\\SiteTreeURLSegmentField.HelpChars", " Special characters are automatically converted or removed."));
        urlsegment.set_help_text(&help_text);
        fields.replace_field("URLSegment", rc(urlsegment), true);

        if let Some(content) = fields.data_field_by_name("Content") {
            content.borrow_mut().base_mut().add_extra_class("stacked");
        }

        // Metadata fields
        let mut meta_field_desc = TextareaField::new("MetaDescription", Some(PhpValue::Str(Self::field_label(e, "MetaDescription"))), PhpValue::Null);
        let mut meta_field_extra = TextareaField::new("ExtraMeta", Some(PhpValue::Str(Self::field_label(e, "ExtraMeta"))), PhpValue::Null);
        // Help text for MetaData on page content editor
        meta_field_desc.base_mut().right_title = Some(e.translate(
            &format!("{CLASS}.METADESCHELP"),
            "Search engines use this content for displaying search results (although it will not influence their ranking).",
        ));
        meta_field_desc.base_mut().add_extra_class("help");
        meta_field_extra.base_mut().right_title = Some(e.translate(
            &format!("{CLASS}.METAEXTRAHELP"),
            "HTML tags for additional meta information. For example <meta name=\"customName\" content=\"your custom content here\">",
        ));
        meta_field_extra.base_mut().add_extra_class("help");
        let mut metadata = ToggleCompositeField::new(
            "Metadata",
            &e.translate(&format!("{CLASS}.MetadataToggle"), "Metadata"),
            vec![rc(meta_field_desc), rc(meta_field_extra)],
        );
        metadata.set_heading_level(4);
        let _ = fields.add_fields_to_tab("Root.Main", vec![rc(metadata)], None);

        // Conditional dependent pages tab
        self.add_dependent_tab(&fields, e);

        if let Ok(Some(tab)) = fields.find_tab("Root.Main") {
            tab.borrow_mut().set_title(PhpValue::Str(e.translate(&format!("{CLASS}.TABCONTENT"), "Main content")));
        }

        // the beforeUpdateCMSFields() callbacks of the page class run after SiteTree's (Extensible::extend()
        // calls them in reverse order of registration)
        let class_name = self.class_name();
        for (class, hook) in CMS_FIELDS_HOOKS.read().unwrap().iter() {
            if *class == class_name {
                hook(self, &fields, e);
            }
        }

        // Necessary for updating URLSegment when changing the default page title.
        // LiveLink is (for better or for worse) used as part of the "is this page new?" detection.
        let mut live_link_field = HiddenField::new("LiveLink", None, PhpValue::Null);
        if let Some(live_link) = self.get_absolute_live_link(true) {
            live_link_field.set_value(PhpValue::Str(live_link));
        }
        fields.push(rc(live_link_field));
        // parent::getCMSFields(): Versioned::updateCMSFields() removes the Version field (not scaffolded here),
        // SiteTreeArchiveExtension::updateCMSFields()
        crate::model::site_tree_archive_extension::update_cms_fields(self, &fields);
        fields
    }

    /// The `<Class>_Information` template of getCMSActions()
    fn information(&self, r: &Renderer) -> String {
        let mut templates = vec![];
        for class in [self.class_name().as_str(), CLASS] {
            templates.push((format!("{class}_Information"), None));
            templates.push((format!("{class}_Information"), Some("Includes")));
            if class == CLASS {
                break;
            }
        }
        let date = |d: &Option<String>| d.as_deref().and_then(framework::view::dbfield::parse_date).map(Value::Datetime).unwrap_or(Value::Null);
        let live = match &self.live {
            Some(l) => {
                // VirtualPage::getField(): the live record reads LastEdited of its source page in the live stage
                let mut last_edited = l.last_edited.clone();
                if l.is_virtual() && l.copy_content_from_id > 0 {
                    if let Some(src) = self.st.store.page_in_stage(l.copy_content_from_id, Stage::Live) {
                        if !src.is_virtual() {
                            last_edited = src.last_edited.clone();
                        }
                    }
                }
                ArrayData::new([("LastEdited", date(&last_edited))]).value()
            }
            None => Value::Null,
        };
        let scope = ArrayData::new([("LastEdited", date(&self.draft.last_edited)), ("Live", live), ("ExistsOnLive", Value::Bool(self.is_published()))]).value();
        match r.engine.find_template_typed(&templates, None) {
            Some(t) => r.render_template(&t, scope, HashMap::new()),
            None => String::new(),
        }
    }

    /// SiteTree::getCMSActions()
    pub fn get_cms_actions(&self, r: &Renderer) -> FieldList {
        let e = r.engine;
        // Get status of page
        let is_on_draft = self.is_on_draft();
        let is_published = self.is_published();
        let stages_differ = self.stages_differ();

        // Check permissions
        let can_publish = self.can_publish();
        let can_unpublish = self.can_unpublish();
        let can_edit = self.can_edit();

        // Major actions appear as buttons immediately visible as page actions.
        let mut major_actions = CompositeField::new(vec![]);
        major_actions.set_name("MajorActions");
        major_actions.base_mut().field_holder_template = Some("SilverStripe\\Forms\\CompositeField_holder_buttongroup".to_string());
        let major_actions = rc(major_actions);
        let push_major = |f: FieldRc| composite_field::push(&major_actions, f);

        // Minor options are hidden behind a drop-up and appear as links (although they are still FormActions).
        let mut more_options = Tab::new("MoreOptions", Some(&e.translate(&format!("{CLASS}.MoreOptions"), "More options")), vec![]);
        more_options.icon = "dot-3".into();
        more_options.base_mut().add_extra_class("popover-actions-simulate popover-actions-simulate--no-icon btn--icon-xl");
        let more_options = rc(more_options);
        let mut root_tab_set = TabSet::new("ActionMenus", None, vec![]);
        root_tab_set.base_mut().add_extra_class("ss-ui-action-tabset action-menus noborder");
        let root_tab_set = rc(root_tab_set);
        composite_field::push(&root_tab_set, more_options.clone());
        let push_more = |f: FieldRc| composite_field::push(&more_options, f);

        // Render page information into the "more-options" drop-up, on the top.
        push_more(rc(LiteralField::new("Information", &self.information(r))));

        // "readonly"/viewing version that isn't the current version of the record: the record is the draft row

        // "unpublish"
        if is_published && is_on_draft && can_unpublish {
            let mut a = FormAction::new("unpublish", &e.translate(&format!("{CLASS}.BUTTONUNPUBLISH"), "Unpublish"));
            a.base_mut().description = Some(e.translate(&format!("{CLASS}.BUTTONUNPUBLISHDESC"), "Remove this page from the published site"));
            a.base_mut().add_extra_class(&format!("btn-secondary{}", if self.is_home_page() { " homepage-warning" } else { "" }));
            push_more(rc(a));
        }

        // "rollback"
        if is_on_draft && is_published && can_edit && stages_differ {
            let mut a = FormAction::new("rollback", &e.translate(&format!("{CLASS}.BUTTONCANCELDRAFT"), "Cancel draft changes"));
            a.base_mut().description = Some(e.translate(&format!("{CLASS}.BUTTONCANCELDRAFTDESC"), "Delete your draft and revert to the currently published page"));
            a.base_mut().add_extra_class("btn-secondary");
            push_more(rc(a));
        }

        // "restore"
        if can_edit && !is_on_draft && is_published {
            let mut a = FormAction::new("revert", &e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RESTORE", "Restore"));
            a.icon = Some("back-in-time".into());
            a.base_mut().add_extra_class("btn-warning");
            a.use_button_tag = true;
            push_major(rc(a));
        }

        // Check if we can restore a deleted page
        // Note: It would be nice to have a canRestore() permission at some point
        if can_edit && !is_on_draft && !is_published {
            // Determine if we should force a restore to root (where once it was a subpage); SiteTree.can_be_root
            let restore_to_root = self.is_parent_archived();
            // "restore"
            let (title, description) = if restore_to_root {
                (
                    e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RESTORE_TO_ROOT", "Restore draft at top level"),
                    e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RESTORE_TO_ROOT_DESC", "Restore the archived version to draft as a top level page"),
                )
            } else {
                (
                    e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RESTORE", "Restore draft"),
                    e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RESTORE_DESC", "Restore the archived version to draft"),
                )
            };
            let mut a = FormAction::new("restore", &title);
            a.icon = Some("back-in-time".into());
            a.base_mut().description = Some(description);
            // setAttribute('data-to-root', $restoreToRoot): false is not rendered
            if restore_to_root {
                a.base_mut().set_attribute("data-to-root", "1");
            }
            a.base_mut().add_extra_class("btn-warning");
            a.use_button_tag = true;
            push_major(rc(a));
        }

        // If a page is on any stage it can be archived
        if (is_on_draft || is_published) && self.can_delete() {
            let title = if is_published {
                e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.UNPUBLISH_AND_ARCHIVE", "Unpublish and archive")
            } else {
                e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.ARCHIVE", "Archive")
            };
            let mut a = FormAction::new("archive", &title);
            a.base_mut().add_extra_class(&format!("delete btn btn-secondary{}", if self.is_home_page() { " homepage-warning" } else { "" }));
            a.base_mut().description = Some(e.translate(&format!("{CLASS}.BUTTONDELETEDESC"), "Remove from draft/live and send to archive"));
            push_more(rc(a));
        }

        // "save", supports an alternate state that is still clickable, but notifies the user that the action is not needed.
        let no_changes_classes = "btn-outline-primary";
        if can_edit && is_on_draft {
            let mut a = FormAction::new("save", &e.translate(&format!("{CLASS}.BUTTONSAVED"), "Saved"));
            a.icon = Some("tick".into());
            a.base_mut().set_attribute("data-icon-alternate", "save");
            a.base_mut().add_extra_class(no_changes_classes);
            a.base_mut().set_attribute("data-btn-alternate-add", "btn-primary");
            a.base_mut().set_attribute("data-btn-alternate-remove", no_changes_classes);
            a.use_button_tag = true;
            a.base_mut().set_attribute("data-text-alternate", e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.SAVEDRAFT", "Save"));
            push_major(rc(a));
        }

        if can_publish && is_on_draft {
            // "publish", as with "save", it supports an alternate state to show when action is needed.
            let mut publish = FormAction::new("publish", &e.translate(&format!("{CLASS}.BUTTONPUBLISHED"), "Published"));
            publish.icon = Some("tick".into());
            publish.base_mut().set_attribute("data-icon-alternate", "rocket");
            publish.base_mut().add_extra_class(no_changes_classes);
            publish.base_mut().set_attribute("data-btn-alternate-add", "btn-primary");
            publish.base_mut().set_attribute("data-btn-alternate-remove", no_changes_classes);
            publish.use_button_tag = true;
            publish.base_mut().set_attribute("data-text-alternate", e.translate(&format!("{CLASS}.BUTTONSAVEPUBLISH"), "Publish"));

            // Set up the initial state of the button to reflect the state of the underlying SiteTree object.
            if stages_differ {
                publish.icon = Some("rocket".into());
                publish.base_mut().add_extra_class("btn-primary");
                publish.set_title(PhpValue::Str(e.translate(&format!("{CLASS}.BUTTONSAVEPUBLISH"), "Publish")));
                publish.base_mut().remove_extra_class(no_changes_classes);
            }
            push_major(rc(publish));
        }

        // Hook for extensions to add/remove actions (updateCMSActions): none
        FieldList::new(vec![major_actions, root_tab_set])
    }

    /// CMSMain::getArchiveWarningMessage()
    pub fn archive_warning_message(&self, e: &Engine) -> String {
        const LAM: &str = admin::left_and_main::LEFT_AND_MAIN;
        // enable_dynamic_archive_warning_message: the record's descendants
        if cms_main_tree::num_children(&self.st.store, self.id()) > 0 {
            e.translate(
                &format!("{LAM}.ArchiveWarningWithChildren"),
                "Warning: This record and all of its child records will be unpublished before being sent to the archive.\\n\\nAre you sure you want to proceed?",
            )
        } else {
            e.translate(&format!("{LAM}.ArchiveWarning"), "Warning: This record will be unpublished before being sent to the archive.\\n\\nAre you sure you want to proceed?")
        }
    }
}

impl EditFormRecord for SiteTreeRecord {
    fn id(&self) -> i64 {
        self.obj.id()
    }
    fn can_view(&self) -> bool {
        SiteTreeRecord::can_view(self)
    }
    fn can_edit(&self) -> bool {
        SiteTreeRecord::can_edit(self)
    }
    fn can_delete(&self) -> bool {
        SiteTreeRecord::can_delete(self)
    }
    fn get_cms_fields(&self, r: &Renderer) -> FieldList {
        SiteTreeRecord::get_cms_fields(self, r.engine)
    }
    fn get_cms_actions(&self, r: &Renderer) -> FieldList {
        SiteTreeRecord::get_cms_actions(self, r)
    }
    /// Form::loadDataFrom($record) reads each field through the record's getters (getMenuTitle() falls back
    /// to the Title when MenuTitle is empty, getParentType()) and relation methods (the many_many relations as
    /// lists of IDs)
    fn load_data(&self) -> PhpValue {
        let rec = self.obj.record();
        let mut data: Vec<(&str, PhpValue)> = rec.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        // VirtualPage::getField(): the virtualised fields come from the source page
        let virtualised = if self.class_name() == crate::model::virtual_page::CLASS {
            crate::model::virtual_page::virtualised_data(&self.st.store, &self.obj)
        } else {
            vec![]
        };
        for (k, v) in data.iter_mut() {
            if let Some((_, value)) = virtualised.iter().find(|(n, _)| n == k) {
                *v = value.clone();
            }
        }
        let title = data.iter().find(|(n, _)| *n == "Title").map(|(_, t)| t.clone()).unwrap_or(PhpValue::Null);
        for (k, v) in data.iter_mut() {
            if *k == "MenuTitle" && v.to_php_string().is_empty() {
                *v = title.clone();
            }
        }
        data.push(("ParentType", PhpValue::str(self.get_parent_type())));
        let store = &self.st.store;
        for (name, table, col) in [
            ("ViewerGroups", "SiteTree_ViewerGroups", "GroupID"),
            ("EditorGroups", "SiteTree_EditorGroups", "GroupID"),
            ("ViewerMembers", "SiteTree_ViewerMembers", "MemberID"),
            ("EditorMembers", "SiteTree_EditorMembers", "MemberID"),
        ] {
            let ids = store.join_ids(table, "SiteTreeID", self.id(), col);
            data.push((name, PhpValue::list(ids.into_iter().map(PhpValue::Int).collect())));
        }
        PhpValue::assoc(data)
    }
    fn navigator_record(&self) -> Option<Rc<dyn NavigatorRecord>> {
        Some(Rc::new(SiteTreeNavigatorRecord {
            class_name: self.class_name(),
            id: self.id(),
            link: if self.archive_date.is_some() && self.record_stage == RecordStage::Archived {
                self.archived_absolute_link()
            } else {
                self.absolute_link_of(&self.draft)
            },
            draft_link: self.is_on_draft().then(|| self.absolute_link_of(&self.draft)),
            live_link: self.live.as_ref().map(|l| self.absolute_link_of(l)),
            archive_date: self.draft.last_edited.clone().unwrap_or_default(),
        }))
    }
}

/// The SiteTree record as a CMSPreviewable of the navigator
struct SiteTreeNavigatorRecord {
    class_name: String,
    id: i64,
    /// AbsoluteLink() of the record
    link: String,
    /// AbsoluteLink() of the draft / live record (None: not in that stage)
    draft_link: Option<String>,
    live_link: Option<String>,
    archive_date: String,
}

impl NavigatorRecord for SiteTreeNavigatorRecord {
    fn class_name(&self) -> String {
        self.class_name.clone()
    }
    fn has_versioned(&self) -> bool {
        true
    }
    fn has_stages(&self) -> bool {
        true
    }
    /// SiteTree::PreviewLink(): AbsoluteLink()
    fn preview_link(&self) -> Option<String> {
        Some(self.link.clone())
    }
    fn stage_preview_link(&self, stage: Stage) -> Option<Option<String>> {
        match stage {
            Stage::Draft => self.draft_link.clone().map(Some),
            Stage::Live => self.live_link.clone().map(Some),
        }
    }
    fn absolute_link(&self) -> Option<String> {
        Some(self.link.clone())
    }
    fn is_archived(&self) -> bool {
        self.draft_link.is_none() && self.live_link.is_none()
    }
    fn is_redirector_page(&self) -> bool {
        self.class_name == crate::model::redirector_page::CLASS
    }
    /// SiteTree.show_stage_link / show_live_link (true, RedirectorPage: false); show_unversioned_preview_link
    /// is not set
    fn config_flag(&self, name: &str) -> bool {
        matches!(name, "show_stage_link" | "show_live_link") && !self.is_redirector_page()
    }
    fn archive_date(&self) -> String {
        self.archive_date.clone()
    }
    /// CMSEditLinkExtension::getCMSEditLink()
    fn cms_edit_link(&self) -> Option<String> {
        Some(format!("admin/pages/edit/show/{}", self.id))
    }
}
}

// ---------------------------------------------------------------------------------------------
// site_tree_settings_fields
// ---------------------------------------------------------------------------------------------

pub mod site_tree_settings_fields {
//! `SilverStripe\CMS\Model\SiteTree::getSettingsFields()` – the "Settings" tab of a page in the CMS
//! (CMSPageSettingsController), with getClassDropdown() and the sources of its Group / Member fields.
//!
//! Not ported: the ParentID filter function (it only filters the `tree` action of the field), the
//! `updateSettingsFields` extension point.

use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use framework::forms::checkbox_field::CheckboxField;
use framework::forms::composite_field::CompositeField;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::searchable_multi_dropdown_field::{SearchableDropdownSource, SearchableMultiDropdownField};
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::tree_dropdown_field::{TreeDropdownField, TreeDropdownNode, TreeDropdownRecord, TreeDropdownSource};
use framework::forms::tree_multiselect_field::TreeMultiselectField;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::raw2xml;
use framework::view::Engine;

use super::site_tree_cms_fields::SiteTreeRecord;
use crate::controllers::cms_main::{i18n_singular_name, SITE_TREE};
use crate::controllers::cms_main_tree::{self, ALLOWED_SUB_CLASSES};
use crate::forms::cms_main_add_form::SiteTreeSource;
use siteconfig::access_sources::{all_groups, group_breadcrumbs, groups_by_permission, MemberSource};

const CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTree";
/// The PHP class name of Group.
pub const GROUP: &str = "SilverStripe\\Security\\Group";

/// SiteTree::scaffoldFormFieldForHasOne(): a TreeDropdownField of the pages (needs the request's store)
pub fn scaffold_site_tree_has_one(a: &framework::forms::form_scaffolder::HasOneArgs) -> Option<framework::forms::form_field::FieldRc> {
    let e = a.ctx.e;
    let source: Rc<dyn TreeDropdownSource> = Rc::new(SiteTreeSource {
        env: a.ctx.env.clone()?,
        search_or_choose: search_or_choose(e, &i18n_singular_name(e, SITE_TREE)),
    });
    Some(rc(TreeDropdownField::new(a.field_name, a.title.clone(), a.class, source)))
}

/// SiteTree::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): a TreeMultiselectField of the
/// pages, in the main tab
pub fn scaffold_site_tree_relation(a: &framework::forms::form_scaffolder::RelationArgs) -> Option<(framework::forms::form_field::FieldRc, bool)> {
    let e = a.ctx.e;
    let source: Rc<dyn TreeDropdownSource> = Rc::new(SiteTreeSource {
        env: a.ctx.env.clone()?,
        search_or_choose: search_or_choose(e, &i18n_singular_name(e, SITE_TREE)),
    });
    Some((rc(TreeMultiselectField::new(a.relation_name, Some(a.title.clone()), a.class, source)), false))
}

/// Group::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): a TreeMultiselectField of the groups
pub fn scaffold_group_relation(a: &framework::forms::form_scaffolder::RelationArgs) -> Option<(framework::forms::form_field::FieldRc, bool)> {
    let e = a.ctx.e;
    let source: Rc<dyn TreeDropdownSource> = Rc::new(GroupSource {
        env: a.ctx.env.clone()?,
        search_or_choose: search_or_choose(e, &e.translate(&format!("{GROUP}.SINGULARNAME"), "Group")),
    });
    Some((rc(TreeMultiselectField::new(a.relation_name, Some(a.title.clone()), GROUP, source)), false))
}

/// SiteTree::fieldLabels()
pub fn site_tree_field_labels(e: &Engine, labels: &mut Vec<(String, String)>) {
    let names = [
        "Title", "MenuTitle", "MetaDescription", "ExtraMeta", "ClassName", "ParentType", "ParentID", "ShowInMenus", "ShowInSearch",
        "ViewerGroups", "EditorGroups", "URLSegment", "Content", "CanViewType", "CanEditType", "Comments", "Visibility", "LinkChangeNote",
    ];
    let mut set = |k: &str, v: String| match labels.iter_mut().find(|(n, _)| n == k) {
        Some(l) => l.1 = v,
        None => labels.push((k.to_string(), v)),
    };
    for n in names {
        set(n, SiteTreeRecord::field_label(e, n));
    }
    set("Parent", e.translate(&format!("{CLASS}.has_one_Parent"), "Parent Page"));
    set("LinkTracking", e.translate(&format!("{CLASS}.many_many_LinkTracking"), "Link Tracking"));
    set("FileTracking", e.translate(&format!("{CLASS}.many_many_ImageTracking"), "Image Tracking"));
    set("BackLinkTracking", e.translate(&format!("{CLASS}.many_many_BackLinkTracking"), "Backlink Tracking"));
}

/// Group::scaffoldFormFieldForHasOne(): a TreeDropdownField of the groups (needs the request's store)
pub fn scaffold_group_has_one(a: &framework::forms::form_scaffolder::HasOneArgs) -> Option<framework::forms::form_field::FieldRc> {
    let e = a.ctx.e;
    let source: Rc<dyn TreeDropdownSource> = Rc::new(GroupSource {
        env: a.ctx.env.clone()?,
        search_or_choose: search_or_choose(e, &e.translate(&format!("{GROUP}.SINGULARNAME"), "Group")),
    });
    Some(rc(TreeDropdownField::new(a.field_name, a.title.clone(), GROUP, source)))
}

/// InheritedPermissions constants
const INHERIT: &str = "Inherit";
const ANYONE: &str = "Anyone";
const LOGGED_IN_USERS: &str = "LoggedInUsers";
const ONLY_THESE_USERS: &str = "OnlyTheseUsers";
const ONLY_THESE_MEMBERS: &str = "OnlyTheseMembers";

impl SiteTreeRecord {
    /// SiteTree::getParentType()
    pub fn get_parent_type(&self) -> &'static str {
        if self.draft.parent_id == 0 { "root" } else { "subpage" }
    }

    /// `Permission::check($code)` for the current member
    fn permission_check(&self, code: &str) -> bool {
        self.member.as_deref().is_some_and(|m| m.check(&[code]))
    }

    /// SiteTree::getClassDropdown()
    fn get_class_dropdown(&self, e: &Engine) -> PhpValue {
        let store = &self.st.store;
        let class_name = self.class_name();
        let parent = if self.draft.parent_id != 0 { cms_main_tree::page(store, self.draft.parent_id) } else { None };
        let mut result: Vec<(String, String)> = vec![];
        for class in ALLOWED_SUB_CLASSES {
            // no page class sets can_be_root: false or is a HiddenClass
            // if the current page type is this the same as the class type always show the page type in the list
            if class_name != *class && !cms_main_tree::can_create(store, self.member.as_deref(), parent.as_deref()) {
                continue;
            }
            result.push((class.to_string(), i18n_singular_name(e, class)));
        }
        // Sort alphabetically, and put current on top
        result.sort_by(|a, b| a.1.cmp(&b.1));
        if let Some(i) = result.iter().position(|(c, _)| *c == class_name) {
            let current = result.remove(i);
            result.insert(0, current);
        }
        PhpValue::assoc(result.iter().map(|(k, v)| (k.as_str(), PhpValue::Str(v.clone()))).collect())
    }

    /// SiteTree::getSettingsFields()
    pub fn get_settings_fields(&self, c: &Rc<LeftAndMain>, e: &Engine) -> FieldList {
        let store = &self.st.store;
        let t = |key: &str, default: &str| e.translate(&format!("{CLASS}.{key}"), default);
        let label = |n: &str| Some(PhpValue::Str(Self::field_label(e, n)));
        let map_fn = |codes: &[&str]| -> Vec<(i64, String)> {
            // Listboxfield values are escaped, use ASCII char instead of &raquo;
            let mut map = groups_by_permission(store, codes);
            map.sort_by(|a, b| a.1.cmp(&b.1));
            map
        };
        let view_all_groups_map = map_fn(&["SITETREE_VIEW_ALL", "ADMIN"]);
        let edit_all_groups_map = map_fn(&["SITETREE_EDIT_ALL", "ADMIN"]);

        let page_location = t("PAGELOCATION", "Page location");
        let parent_type = rc(OptionsetField::new(
            "ParentType",
            Some(PhpValue::Str(page_location.clone())),
            PhpValue::assoc(vec![
                ("root", PhpValue::Str(t("PARENTTYPE_ROOT", "Top-level page"))),
                ("subpage", PhpValue::Str(t("PARENTTYPE_SUBPAGE", "Sub-page underneath a parent page"))),
            ]),
            PhpValue::Null,
        ));
        let site_tree_source: Rc<dyn TreeDropdownSource> = Rc::new(SiteTreeSource {
            env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(c.st.clone())),
            search_or_choose: search_or_choose(e, &i18n_singular_name(e, SITE_TREE)),
        });
        let mut parent_id = TreeDropdownField::new("ParentID", label("ParentID"), SITE_TREE, site_tree_source);
        parent_id.label_field = "MenuTitle".into();
        // This filter ensures that the ParentID dropdown selection does not show this node,
        // or its descendents, as this causes vanishing bugs
        let own_id = self.id();
        parent_id.filter_function = Some(Rc::new(move |node: &framework::forms::tree_dropdown_field::TreeDropdownNode| node.id != own_id));
        let parent_id_field = rc(parent_id);
        let parent_type_selector = rc(CompositeField::new(vec![parent_type.clone(), parent_id_field]));
        parent_type_selector.borrow_mut().set_title(PhpValue::Str(page_location));

        let visibility = rc(FieldGroup::new(
            None,
            vec![
                rc(CheckboxField::new("ShowInMenus", label("ShowInMenus"), PhpValue::Null)),
                rc(CheckboxField::new("ShowInSearch", label("ShowInSearch"), PhpValue::Null)),
            ],
        ));
        let viewers_options_field = rc(OptionsetField::new(
            "CanViewType",
            Some(PhpValue::Str(t("ACCESSHEADER", "Who can view this page?"))),
            PhpValue::arr(),
            PhpValue::Null,
        ));
        let group_source: Rc<dyn TreeDropdownSource> = Rc::new(GroupSource {
            env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(c.st.clone())),
            search_or_choose: search_or_choose(e, &e.translate(&format!("{GROUP}.SINGULARNAME"), "Group")),
        });
        let member_source: Rc<dyn SearchableDropdownSource> = Rc::new(MemberSource { controller: c.clone() });
        let viewer_groups_field = rc(TreeMultiselectField::new("ViewerGroups", Some(PhpValue::Str(t("VIEWERGROUPS", "Viewer Groups"))), GROUP, group_source.clone()));
        let mut viewer_members = SearchableMultiDropdownField::new(
            &e.i18n,
            "ViewerMembers",
            Some(PhpValue::Str(t("VIEWERMEMBERS", "Viewer Users"))),
            Some(member_source.clone()),
            PhpValue::Null,
            "Title",
        );
        viewer_members.set_is_lazy_loaded(true);
        let viewer_members_field = rc(viewer_members);
        let editors_options_field = rc(OptionsetField::new(
            "CanEditType",
            Some(PhpValue::Str(t("EDITHEADER", "Who can edit this page?"))),
            PhpValue::arr(),
            PhpValue::Null,
        ));
        let editor_groups_field = rc(TreeMultiselectField::new("EditorGroups", Some(PhpValue::Str(t("EDITORGROUPS", "Editor Groups"))), GROUP, group_source));
        let mut editor_members = SearchableMultiDropdownField::new(
            &e.i18n,
            "EditorMembers",
            Some(PhpValue::Str(t("EDITORMEMBERS", "Editor Users"))),
            Some(member_source),
            PhpValue::Null,
            "Title",
        );
        editor_members.set_is_lazy_loaded(true);
        let editor_members_field = rc(editor_members);

        let tab_behaviour = rc(Tab::new(
            "Settings",
            None,
            vec![
                rc(DropdownField::new("ClassName", label("ClassName"), self.get_class_dropdown(e), PhpValue::Null)),
                parent_type_selector.clone(),
                visibility.clone(),
                viewers_options_field.clone(),
                viewer_groups_field.clone(),
                viewer_members_field.clone(),
                editors_options_field.clone(),
                editor_groups_field.clone(),
                editor_members_field.clone(),
            ],
        ));
        let fields = FieldList::new(vec![rc(TabSet::new("Root", None, vec![tab_behaviour.clone()]))]);

        parent_type.borrow_mut().base_mut().add_extra_class("noborder");
        {
            let mut v = visibility.borrow_mut();
            v.set_name("Visibility");
            v.set_title(PhpValue::Str(Self::field_label(e, "Visibility")));
        }
        parent_type_selector.borrow_mut().base_mut().add_extra_class("parentTypeSelector");
        tab_behaviour.borrow_mut().set_title(PhpValue::Str(t("TABBEHAVIOUR", "Behavior")));

        // Make page location fields read-only if the user doesn't have the appropriate permission
        if !self.permission_check("SITETREE_REORGANISE") {
            fields.make_field_readonly(&["ParentType"]);
            if self.get_parent_type() == "root" {
                fields.remove_by_name("ParentID", false);
            } else {
                fields.make_field_readonly(&["ParentID"]);
            }
        }

        let inherit_message = if self.draft.parent_id != 0 {
            t("INHERIT", "Inherit from parent page")
        } else {
            t("INHERITSITECONFIG", "Inherit from site access settings")
        };
        let mut viewers_options_source = vec![
            (INHERIT, inherit_message),
            (ANYONE, t("ACCESSANYONE", "Anyone")),
            (LOGGED_IN_USERS, t("ACCESSLOGGEDIN", "Logged-in users")),
            (ONLY_THESE_USERS, t("ACCESSONLYTHESE", "Only these groups (choose from list)")),
            (ONLY_THESE_MEMBERS, t("ACCESSONLYMEMBERS", "Only these users (choose from list)")),
        ];
        let to_source = |s: &[(&str, String)]| PhpValue::assoc(s.iter().map(|(k, v)| (*k, PhpValue::Str(v.clone()))).collect());
        set_source(&viewers_options_field, to_source(&viewers_options_source));
        // Editors have same options, except no "Anyone"
        viewers_options_source.retain(|(k, _)| *k != ANYONE);
        set_source(&editors_options_field, to_source(&viewers_options_source));

        let group_list = |map: &[(i64, String)]| map.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>().join(", ");
        if !view_all_groups_map.is_empty() {
            viewer_groups_field.borrow_mut().base_mut().description = Some(e.t(
                &format!("{CLASS}.VIEWER_GROUPS_FIELD_DESC"),
                "Groups with global view permissions: {groupList}",
                &[("groupList", group_list(&view_all_groups_map))],
            ));
        }
        if !edit_all_groups_map.is_empty() {
            editor_groups_field.borrow_mut().base_mut().description = Some(e.t(
                &format!("{CLASS}.EDITOR_GROUPS_FIELD_DESC"),
                "Groups with global edit permissions: {groupList}",
                &[("groupList", group_list(&edit_all_groups_map))],
            ));
        }

        if !self.permission_check("SITETREE_GRANT_ACCESS") {
            let can_view_type = self.obj.get_str("CanViewType");
            fields.make_field_readonly(&["CanViewType"]);
            if can_view_type == ONLY_THESE_USERS {
                fields.make_field_readonly(&["ViewerGroups"]);
                fields.remove_by_name("ViewerMembers", false);
            } else if can_view_type == ONLY_THESE_MEMBERS {
                fields.make_field_readonly(&["ViewerMembers"]);
                fields.remove_by_name("ViewerGroups", false);
            } else {
                fields.remove_by_name("ViewerGroups", false);
                fields.remove_by_name("ViewerMembers", false);
            }

            let can_edit_type = self.obj.get_str("CanEditType");
            fields.make_field_readonly(&["CanEditType"]);
            if can_edit_type == ONLY_THESE_USERS {
                fields.make_field_readonly(&["EditorGroups"]);
                fields.remove_by_name("EditorMembers", false);
            } else if can_edit_type == ONLY_THESE_MEMBERS {
                fields.make_field_readonly(&["EditorMembers"]);
                fields.remove_by_name("EditorGroups", false);
            } else {
                fields.remove_by_name("EditorGroups", false);
                fields.remove_by_name("EditorMembers", false);
            }
        }
        fields
    }
}

/// OptionsetField::setSource()
fn set_source(field: &framework::forms::form_field::FieldRc, source: PhpValue) {
    if let Some(f) = field.borrow_mut().downcast_mut::<OptionsetField>() {
        f.single_select_field.select_field.set_source(source);
    }
}

/// `_t('SilverStripe\Forms\DropdownField.SEARCH_OR_CHOOSE_MODEL', '(Search or choose {name})', ...)`
fn search_or_choose(e: &Engine, name: &str) -> String {
    e.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", name.to_string())])
}

/// The Group side of a TreeDropdownField / TreeMultiselectField (label and title field: Title)
pub struct GroupSource {
    /// the request's data store
    pub env: Rc<dyn framework::forms::file_handle_field::StoreHolder>,
    /// The empty title: "(Search or choose …)".
    pub search_or_choose: String,
}

impl GroupSource {
    fn node(g: &(i64, String, i64)) -> TreeDropdownNode {
        TreeDropdownNode { id: g.0, parent_id: g.2, class_name: GROUP.into(), title: PhpValue::Str(g.1.clone()), treetitle: PhpValue::Str(g.1.clone()) }
    }
    /// `Group::get()` (Group has no default_sort: the table order)
    fn groups(&self) -> Vec<(i64, String, i64)> {
        let mut groups = all_groups(self.env.store());
        groups.sort_by_key(|g| g.0);
        groups
    }
}

impl TreeDropdownSource for GroupSource {
    fn singleton(&self) -> TreeDropdownNode {
        TreeDropdownNode { id: 0, parent_id: 0, class_name: GROUP.into(), title: PhpValue::Null, treetitle: PhpValue::str("") }
    }
    fn node(&self, id: i64) -> Option<TreeDropdownNode> {
        self.groups().iter().find(|g| g.0 == id).map(Self::node)
    }
    fn children(&self, id: i64) -> Vec<TreeDropdownNode> {
        self.groups().iter().filter(|g| g.2 == id).map(Self::node).collect()
    }
    /// Hierarchy::numChildren() after TreeDropdownField::tree() → prepopulate_numchildren_cache(Group):
    /// the query is built from `singleton(Group)->stageChildren(true, true)`, but Group::stageChildren()
    /// ignores its parameters and filters on the singleton's ParentID = 0, so the complete cache only knows
    /// the root's children – every group except the root has 0 children (jstree-leaf), even though its children are rendered.
    fn num_children(&self, id: i64) -> usize {
        if id == 0 { self.groups().iter().filter(|g| g.2 == 0).count() } else { 0 }
    }
    fn search_results(&self, _label_field: &str, search: &str) -> Vec<TreeDropdownNode> {
        let search = search.to_lowercase();
        self.groups().iter().filter(|g| g.1.to_lowercase().contains(&search)).map(Self::node).collect()
    }
    fn by_ids(&self, ids: &[i64]) -> Vec<TreeDropdownNode> {
        self.groups().iter().filter(|g| ids.contains(&g.0)).map(Self::node).collect()
    }
    /// `DataList::create(Group)->max('LastEdited')`
    fn cache_key(&self) -> PhpValue {
        self.env
            .store()
            .prepared("SELECT MAX(\"LastEdited\") FROM \"Group\"", &[])
            .unwrap_or_default()
            .first()
            .and_then(|r| r.first().map(|(_, v)| v.clone()))
            .unwrap_or(PhpValue::Null)
    }
    fn object_for_key(&self, _key_field: &str, _title_field: &str, _label_field: &str, key: &PhpValue) -> Option<TreeDropdownRecord> {
        let id = key.to_php_string().parse::<i64>().ok()?;
        let groups = self.groups();
        let g = groups.iter().find(|g| g.0 == id)?;
        let crumbs = group_breadcrumbs(&groups, id, "\u{0}");
        Some(TreeDropdownRecord {
            id: PhpValue::Int(g.0),
            title: PhpValue::Str(g.1.clone()),
            treetitle: PhpValue::Str(raw2xml(&g.1)),
            ancestor_titles: crumbs.split('\u{0}').map(str::to_string).collect(),
        })
    }
    fn search_or_choose_model(&self) -> String {
        self.search_or_choose.clone()
    }
}
}

// ---------------------------------------------------------------------------------------------
// site_tree_dependent_pages
// ---------------------------------------------------------------------------------------------

pub mod site_tree_dependent_pages {
//! `SiteTree::DependentPages()` and the "Dependent pages" tab of SiteTree::getCMSFields(): a lazy loaded
//! GridField of the pages that link to the page (content links, virtual pages, redirector pages).
//!
//! Not ported: content links from records that are not pages (BackLinkTracking() of other parent classes),
//! the Subsite column.

use std::rc::Rc;

use framework::forms::field_list::FieldList;
use framework::forms::form_field::{rc, FieldRc};
use framework::forms::grid_field::grid_field::{ArrayRecord, GridFieldComponent, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_button_row::GridFieldButtonRow;
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::grid_field_filter_header::GridFieldFilterHeader;
use framework::forms::grid_field::grid_field_lazy_loader::GridFieldLazyLoader;
use framework::forms::grid_field::grid_field_page_count::GridFieldPageCount;
use framework::forms::grid_field::grid_field_paginator::GridFieldPaginator;
use framework::forms::grid_field::grid_field_sortable_header::GridFieldSortableHeader;
use framework::forms::grid_field::grid_field_toolbar_header::GridFieldToolbarHeader;
use framework::forms::grid_field_form_field::GridFieldFormField;
use framework::forms::literal_field::LiteralField;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::raw2xml;
use framework::view::value::Value;
use framework::view::Engine;
use framework::control::http::absolute_url;
use framework::view::render::with_current;

use super::site_tree_cms_fields::SiteTreeRecord;
use crate::controllers::cms_main::{i18n_plural_name, i18n_singular_name};
use crate::controllers::cms_main_tree::ALLOWED_SUB_CLASSES;

const CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTree";
const SITE_TREE_CLASS: &str = CLASS;

/// A page of DependentPages(): ID, ClassName, Title and the DependentLinkType select field
pub struct DependentPage {
    /// `ID`
    pub id: i64,
    /// `ClassName`
    pub class_name: String,
    /// `Title`
    pub title: Option<String>,
    /// `DependentLinkType`: how the page depends on this one.
    pub link_type: &'static str,
}

/// The page classes of `DataObject::get($class)` (the class and its subclasses)
fn classes_of(class: &str) -> Vec<&'static str> {
    match class {
        SITE_TREE_CLASS => {
            let mut c = vec![SITE_TREE_CLASS];
            c.extend(ALLOWED_SUB_CLASSES.iter().copied());
            c
        }
        // every other page class extends Page
        "Page" => ALLOWED_SUB_CLASSES.to_vec(),
        other => ALLOWED_SUB_CLASSES.iter().copied().filter(|c| *c == other).collect(),
    }
}

impl SiteTreeRecord {
    /// `DataObject::get($class)->where(...)` on the draft table with `$select` as DependentLinkType
    fn dependent_rows(&self, sql: &str, params: &[PhpValue], link_type: &'static str) -> Vec<DependentPage> {
        self.st
            .store
            .prepared(sql, params)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                DependentPage {
                    id: get(0).to_int(),
                    class_name: get(1).to_php_string(),
                    title: match get(2) {
                        PhpValue::Null => None,
                        v => Some(v.to_php_string()),
                    },
                    link_type,
                }
            })
            .collect()
    }

    /// The pages of a relation of a version record: the SiteTree versions as of its LastEdited matching `cond`
    /// (on the `_Versions` tables), ordered by Sort
    fn archived_dependent_rows(&self, date: &str, class: &str, cond: &str, params: Vec<PhpValue>, link_type: &'static str) -> Vec<DependentPage> {
        let mode = versioned::versioned::VersionedMode::Archive { date: date.to_string(), stage: framework::orm::Stage::Draft };
        versioned::versioned::select_versions(&self.st.store, class, &mode, cond, params, Some("Sort"))
            .unwrap_or_default()
            .iter()
            .map(|o| DependentPage {
                id: o.id(),
                class_name: o.class().to_string(),
                title: match o.get_field("Title") {
                    PhpValue::Null => None,
                    v => Some(v.to_php_string()),
                },
                link_type,
            })
            .collect()
    }

    /// SiteTree::DependentPages($includeVirtuals)
    pub fn dependent_pages(&self, include_virtuals: bool) -> Vec<DependentPage> {
        let mut items = vec![];
        // If the record hasn't been written yet, it cannot be depended on yet
        if self.id() == 0 {
            return items;
        }
        // BackLinkTracking(): the parent records of the SiteTreeLink rows of this page, per parent class
        // (columnUnique() has no sort: the classes in the order of their first link)
        let parent_classes: Vec<String> = self
            .st
            .store
            .prepared(
                "SELECT \"ParentClass\" FROM \"SiteTreeLink\" WHERE \"LinkedID\" = ? AND \"ParentClass\" IS NOT NULL GROUP BY \"ParentClass\" ORDER BY MIN(\"ID\")",
                &[PhpValue::Int(self.id())],
            )
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.first().map(|(_, v)| v.to_php_string()))
            .collect();
        for parent_class in parent_classes {
            let classes = classes_of(&parent_class);
            if classes.is_empty() {
                continue;
            }
            let in_classes = vec!["?"; classes.len()].join(", ");
            let sql = format!(
                "SELECT \"SiteTree\".\"ID\", \"SiteTree\".\"ClassName\", \"SiteTree\".\"Title\" FROM \"SiteTree\" \
                 INNER JOIN \"SiteTreeLink\" ON \"SiteTreeLink\".\"ParentID\" = \"SiteTree\".\"ID\" \
                 WHERE \"SiteTreeLink\".\"LinkedID\" = ? AND \"SiteTreeLink\".\"ParentClass\" = ? AND \"SiteTree\".\"ClassName\" IN ({in_classes}) \
                 ORDER BY \"SiteTree\".\"Sort\""
            );
            let mut params = vec![PhpValue::Int(self.id()), PhpValue::Str(parent_class.clone())];
            params.extend(classes.iter().map(|c| PhpValue::str(*c)));
            if let Some(date) = &self.archive_date {
                let cond = format!(
                    "\"SiteTree_Versions\".\"RecordID\" IN (SELECT \"ParentID\" FROM \"SiteTreeLink\" WHERE \"LinkedID\" = ? AND \"ParentClass\" = ?) AND \"SiteTree_Versions\".\"ClassName\" IN ({in_classes})"
                );
                items.extend(self.archived_dependent_rows(date, crate::model::site_tree::CLASS, &cond, params, "Content link"));
                continue;
            }
            items.extend(self.dependent_rows(&sql, &params, "Content link"));
        }
        // Virtual pages
        if include_virtuals && let Some(date) = &self.archive_date {
            items.extend(self.archived_dependent_rows(
                date,
                crate::model::virtual_page::CLASS,
                "\"VirtualPage_Versions\".\"CopyContentFromID\" = ?",
                vec![PhpValue::Int(self.id())],
                "Virtual page",
            ));
        } else if include_virtuals {
            items.extend(self.dependent_rows(
                "SELECT \"SiteTree\".\"ID\", \"SiteTree\".\"ClassName\", \"SiteTree\".\"Title\" FROM \"SiteTree\" \
                 INNER JOIN \"VirtualPage\" ON \"VirtualPage\".\"ID\" = \"SiteTree\".\"ID\" \
                 WHERE \"VirtualPage\".\"CopyContentFromID\" = ? ORDER BY \"SiteTree\".\"Sort\"",
                &[PhpValue::Int(self.id())],
                "Virtual page",
            ));
        }
        // Redirector pages
        items.extend(self.dependent_rows(
            "SELECT \"SiteTree\".\"ID\", \"SiteTree\".\"ClassName\", \"SiteTree\".\"Title\" FROM \"SiteTree\" \
             INNER JOIN \"RedirectorPage\" ON \"RedirectorPage\".\"ID\" = \"SiteTree\".\"ID\" \
             WHERE \"RedirectorPage\".\"RedirectionType\" = 'Internal' AND \"RedirectorPage\".\"LinkToID\" = ? ORDER BY \"SiteTree\".\"Sort\"",
            &[PhpValue::Int(self.id())],
            "Redirector page",
        ));
        items
    }

    /// The DependentPages GridField of getCMSFields(): GridFieldConfig_Base with GridFieldLazyLoader
    fn dependent_table(&self, e: &Engine, pages: &[DependentPage]) -> FieldRc {
        let list: Vec<Rc<dyn GridRecord>> = pages
            .iter()
            .map(|p| {
                let fields = vec![
                    ("Title".to_string(), p.title.clone().map(Value::varchar).unwrap_or(Value::Null)),
                    ("DependentLinkType".to_string(), Value::varchar(p.link_type)),
                ];
                Rc::new(ArrayRecord::new(p.id, &p.class_name, fields)) as Rc<dyn GridRecord>
            })
            .collect();
        // ArrayList::dataClass(): the class of the first item
        let data_class = pages.first().map(|p| p.class_name.clone()).unwrap_or_else(|| SITE_TREE_CLASS.into());
        let columns = vec![
            ("Title".to_string(), Self::field_label(e, "Title")),
            ("DependentLinkType".to_string(), e.translate(&format!("{CLASS}.DependtPageColumnLinkType"), "Link type")),
        ];
        let names: Vec<String> = columns.iter().map(|(k, _)| k.clone()).collect();
        let model = GridModel {
            class: data_class.clone(),
            plural_name: i18n_plural_name(e, &data_class),
            summary_fields: columns.clone(),
            searchable_fields: vec!["Title".into()],
            // ArrayList::canSortBy() / canFilterBy()
            sortable: names.clone(),
            filterable: names,
            general_search_field: "q".into(),
            require_sudo_mode: false,
            search_fields: vec![],
        };
        let untitled: Vec<(String, String)> = pages
            .iter()
            .map(|p| {
                let name = i18n_singular_name(e, &p.class_name);
                (p.class_name.clone(), e.t(&format!("{CLASS}.UntitledDependentObject"), "Untitled {instanceType}", &[("instanceType", name)]))
            })
            .collect();
        let title_format: Formatter = Rc::new(move |_v, item, r| {
            let title = item.field("Title").raw(r);
            let untitled = untitled.iter().find(|(c, _)| *c == item.class_name()).map(|(_, u)| u.clone()).unwrap_or_default();
            // a page has getCMSEditLink(): CMSEditLinkExtension::getCMSEditLink() → Director::absoluteURL()
            let link = format!("admin/pages/edit/show/{}", item.id());
            let link = with_current(|_, req| absolute_url(&link, req)).unwrap_or(link);
            format!(
                "<a href=\"{}\" class=\"dependent-content__edit-link {}\">{}</a>",
                link,
                if title.is_empty() { "dependent-content__edit-link--untitled" } else { "" },
                if title.is_empty() { untitled } else { raw2xml(&title) },
            )
        });
        let mut data_columns = GridFieldDataColumns::default();
        data_columns.display_fields = columns;
        data_columns.field_formatting = vec![("Title".into(), title_format)];
        // GridFieldConfig_Base + GridFieldLazyLoader
        let components: Vec<Rc<dyn GridFieldComponent>> = vec![
            Rc::new(GridFieldToolbarHeader),
            Rc::new(GridFieldButtonRow::new("before")),
            Rc::new(GridFieldSortableHeader::default()),
            Rc::new(GridFieldFilterHeader::default()),
            Rc::new(data_columns),
            Rc::new(GridFieldPageCount::new("toolbar-header-right")),
            Rc::new(GridFieldPaginator::new(None)),
            Rc::new(GridFieldLazyLoader),
        ];
        rc(GridFieldFormField::new("DependentPages", Some(PhpValue::Bool(false)), model, list, components))
    }

    /// getCMSFields(): the conditional dependent pages tab
    pub(crate) fn add_dependent_tab(&self, fields: &FieldList, e: &Engine) {
        let pages = self.dependent_pages(true);
        if pages.is_empty() {
            return;
        }
        let note = format!(
            "<p>{}</p>",
            e.translate(
                &format!("{CLASS}.DEPENDENT_NOTE"),
                "The following pages depend on this page. This includes virtual pages, redirector pages, and pages with content links."
            )
        );
        let table = self.dependent_table(e, &pages);
        let _ = fields.add_fields_to_tab("Root.Dependent", vec![rc(LiteralField::new("DependentNote", &note)), table], None);
        if let Ok(Some(tab)) = fields.find_tab("Root.Dependent") {
            tab.borrow_mut().set_title(PhpValue::Str(format!("{} ({})", e.translate(&format!("{CLASS}.TABDEPENDENT"), "Dependent pages"), pages.len())));
        }
    }
}
}

// ---------------------------------------------------------------------------------------------
// site_tree_history
// ---------------------------------------------------------------------------------------------

pub mod site_tree_history {
//! SiteTree::canView(), canEdit() and AbsoluteLink() of a version record, for the history viewer API
//! of silverstripe/versioned-admin (HistoryViewerController calls them on records read with
//! Versioned::get_all_versions()).
//! Rust difference: canEdit() checks the draft tree record (its CanEditType and parents), not the
//! values of the version.

use sea_query::{Alias, Expr, ExprTrait, Query};

use admin::admin_controller::AdminRequest;
use framework::orm::data_object::DataObject;
use framework::orm::get_i64;
use versioned_admin::controllers::history_viewer_controller::HistoryRecord;

use super::{SiteTree, SiteTreeStore};
use crate::controllers::cms_main_tree;

/// The SiteTree side of the history viewer (HistoryViewerController).
pub struct SiteTreeHistory;

/// The SiteTreeHistory instance.
pub static HISTORY: SiteTreeHistory = SiteTreeHistory;

impl SiteTreeHistory {
    /// the read model of a version row of SiteTree_Versions (ID = RecordID)
    fn version_page(st: &AdminRequest, record: &DataObject) -> Option<SiteTree> {
        let v = Alias::new("SiteTree_Versions");
        let q = Query::select()
            .column((v.clone(), sea_query::Asterisk))
            .from(v.clone())
            .and_where(Expr::col((v.clone(), Alias::new("RecordID"))).eq(record.id()))
            .and_where(Expr::col((v, Alias::new("Version"))).eq(record.get_field("Version").to_int()))
            .to_owned();
        let rows = st.store.rows(&q);
        let r = rows.first()?;
        let mut rec = SiteTree::from_row(r);
        rec.id = get_i64(r, "RecordID");
        Some(rec)
    }
}

impl HistoryRecord for SiteTreeHistory {
    fn can_view(&self, st: &AdminRequest, record: &DataObject) -> bool {
        Self::version_page(st, record).is_some_and(|p| st.store.can_view(&p))
    }

    fn can_edit(&self, st: &AdminRequest, record: &DataObject) -> bool {
        let member = st.member.as_deref();
        match cms_main_tree::page(&st.store, record.id()) {
            Some(p) => cms_main_tree::can_edit(&st.store, member, &p),
            None => member.is_some_and(|m| m.has_permission(&["SITETREE_EDIT_ALL"])),
        }
    }

    /// SiteTree::AbsoluteLink(): Director::absoluteURL(Link()); records read from the _Versions tables get no
    /// `?stage=` (VersionedStateExtension)
    fn version_record(&self, st: &std::rc::Rc<AdminRequest>, record: &DataObject) -> Option<Box<dyn admin::left_and_main::EditFormRecord>> {
        let page = Self::version_page(st, record)?;
        Some(Box::new(super::site_tree_cms_fields::SiteTreeRecord::from_version(st, record.clone(), std::rc::Rc::new(page))))
    }

    /// SiteTree::doRestoreToStage()
    fn restore_to_draft(&self, st: &AdminRequest, record: &mut DataObject) -> Result<Option<DataObject>, framework::orm::data_object::OrmError> {
        let restored = crate::model::site_tree::SiteTree::do_restore_to_stage(&st.store, record)?;
        crate::controllers::cms_main_tree::flush_cache(&st.store);
        Ok(restored)
    }

    /// SiteTree::CMSEditLink()
    fn cms_edit_link(&self, record: &DataObject) -> Option<String> {
        Some(format!("admin/pages/edit/show/{}", record.id()))
    }

    /// i18n_singular_name() of the SiteTree classes
    fn i18n_singular_name(&self, engine: &framework::view::Engine, class: &str) -> String {
        crate::controllers::cms_main::i18n_singular_name(engine, class)
    }

    fn absolute_link(&self, st: &AdminRequest, record: &DataObject) -> Option<String> {
        let page = Self::version_page(st, record)?;
        let base = st.req.absolute_base_url();
        Some(match crate::view::PageData::link(&st.store, &page, None).replace("?stage=Stage", "") {
            l if l == "/" => base,
            l => framework::control::absolute_url(&base, &l),
        })
    }
}

/// The SiteTree methods of the "Used on" table (UsedOnTable::usage())
pub struct SiteTreeUsage;
/// The SiteTreeUsage instance.
pub static USAGE: SiteTreeUsage = SiteTreeUsage;

impl admin::forms::used_on_table::UsageRecord for SiteTreeUsage {
    fn i18n_singular_name(&self, engine: &framework::view::Engine, class: &str) -> String {
        crate::controllers::cms_main::i18n_singular_name(engine, class)
    }

    /// CMSEditLinkExtension::updateCMSEditLink(): Director::absoluteURL(CMSMain::LinkRecordEdit($id))
    fn cms_edit_link(&self, st: &AdminRequest, record: &DataObject) -> Option<String> {
        Some(framework::control::absolute_url(&st.req.absolute_base_url(), &format!("admin/pages/edit/show/{}", record.id())))
    }
}
}
