//! `SilverStripe\CMS\Reports` – the CMS reports (cms/code/Reports)

pub mod broken_files_report;
pub mod broken_links_report;
pub mod broken_redirector_pages_report;
pub mod broken_virtual_pages_report;
pub mod empty_pages_report;
pub mod recently_edited_report;

const REDIRECTOR_PAGE: &str = "SilverStripe\\CMS\\Model\\RedirectorPage";
const VIRTUAL_PAGE: &str = "SilverStripe\\CMS\\Model\\VirtualPage";

/// Register the reports (ClassInfo::subclassesFor(Report::class))
pub fn register() {
    ::reports::site_wide_content_report::reports::sitewide_content_report::set_page_source(sitewide_pages);
    ::reports::report::register(&broken_files_report::CLASS);
    ::reports::report::register(&broken_links_report::CLASS);
    ::reports::report::register(&broken_redirector_pages_report::CLASS);
    ::reports::report::register(&broken_virtual_pages_report::CLASS);
    ::reports::report::register(&empty_pages_report::CLASS);
    ::reports::report::register(&recently_edited_report::CLASS);
}

use std::any::Any;
use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;
use ::reports::report::{status_flag_markup, ReportColumn};

use crate::controllers::cms_main_tree::{self, TreePage};
use crate::model::SiteTreeStore;

/// The SiteTree columns a report's DataList can sort by
pub(crate) const SITE_TREE_SORTABLE: &[&str] = &["ID", "ClassName", "LastEdited", "Created", "Title", "MenuTitle", "URLSegment", "Content", "Sort", "ParentID"];

/// A SiteTree record of a report (CMSPreviewable: CMSEditLink, Versioned status flags)
pub(crate) struct PageRecord {
    pub page: Rc<TreePage>,
    pub cms_edit_link: String,
    pub flags: Vec<(&'static str, String, String)>,
    pub extra: Vec<(String, Value)>,
}

impl GridRecord for PageRecord {
    fn id(&self) -> i64 {
        self.page.id
    }

    fn class_name(&self) -> String {
        self.page.class_name.clone()
    }

    fn field(&self, name: &str) -> Value {
        match name {
            "ID" => Value::Int(self.page.id),
            "Title" => self.page.title.clone().map(Value::varchar).unwrap_or(Value::Null),
            "MenuTitle" => self.page.menu_title.clone().map(Value::varchar).unwrap_or(Value::Null),
            "URLSegment" => self.page.url_segment.clone().map(Value::varchar).unwrap_or(Value::Null),
            "ParentID" => Value::Int(self.page.parent_id),
            "CMSEditLink" => Value::text(self.cms_edit_link.as_str()),
            _ => self.extra.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(Value::Null),
        }
    }

    fn status_flag_markup(&self, css_class: &str) -> String {
        status_flag_markup(&self.flags, css_class)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// SiteTree::getCMSEditLink() (absolute)
pub(crate) fn cms_edit_link(st: &AdminRequest, id: i64) -> String {
    framework::control::absolute_url(&st.req.absolute_base_url(), &format!("admin/pages/edit/show/{id}"))
}

/// The draft pages matching a WHERE clause, in the given order
pub(crate) fn page_records(st: &AdminRequest, where_sql: &str, params: &[PhpValue], order: &str, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let sql = format!("SELECT `ID` FROM `SiteTree` WHERE {where_sql} ORDER BY {order}");
    let ids: Vec<i64> = st
        .store
        .prepared(&sql, params)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| row.into_iter().next().and_then(|(_, v)| v.as_int().or_else(|| v.as_str().and_then(|s| s.parse().ok()))))
        .collect();
    ids.into_iter()
        .filter_map(|id| cms_main_tree::page(&st.store, id))
        .map(|page| {
            Rc::new(PageRecord { cms_edit_link: cms_edit_link(st, page.id), flags: page.status_flags(r.engine), page, extra: vec![] }) as Rc<dyn GridRecord>
        })
        .collect()
}

/// `"Title" => ["title" => "Title", "link" => true]`
pub(crate) fn title_link_columns(_st: &AdminRequest, _r: &Renderer) -> Vec<ReportColumn> {
    vec![ReportColumn::new("Title", "Title").link()]
}

/// SiteTree::RelativeLink() (nested URLs; the home page is `/`)
pub(crate) fn relative_link(st: &AdminRequest, page: &Rc<TreePage>) -> String {
    if page.is_home_page() {
        return "/".into();
    }
    let mut segments: Vec<String> = cms_main_tree::ancestors(&st.store, page).iter().map(|p| p.url_segment.clone().unwrap_or_default()).collect();
    segments.reverse();
    segments.join("/")
}

/// SitewideContentReport pages: `Versioned::get_by_stage(SiteTree::class, 'Stage')`
fn sitewide_pages(st: &AdminRequest, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    use ::reports::site_wide_content_report::reports::sitewide_content_report::ContentRecord;
    let rows = st.store.prepared("SELECT `ID`, `Created`, `LastEdited`, `MetaDescription` FROM `SiteTree` ORDER BY `Sort` ASC", &[]).unwrap_or_default();
    let base = st.req.absolute_base_url();
    rows.into_iter()
        .filter_map(|row| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let id = get("ID").as_int().or_else(|| get("ID").as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
            let date = |k: &str| get(k).as_str().and_then(framework::view::dbfield::parse_date).map(Value::Datetime).unwrap_or(Value::Null);
            let page = cms_main_tree::page(&st.store, id)?;
            let relative = relative_link(st, &page);
            // SiteTree::AbsoluteLink(): Director::absoluteURL(Link()) – a RedirectorPage links to its target
            let absolute = match st.store.page_by_id(page.id) {
                // records read in the CMS reading mode (Stage) get no `?stage=` (VersionedStateExtension)
                Some(rec) => match crate::view::PageData::link(&st.store, &rec, None).replace("?stage=Stage", "") {
                    l if l == "/" => base.clone(),
                    l => framework::control::absolute_url(&base, &l),
                },
                None => framework::control::absolute_url(&base, &relative),
            };
            let fields = vec![
                ("Title".to_string(), page.title.clone().map(Value::varchar).unwrap_or(Value::Null)),
                ("Created".to_string(), date("Created")),
                ("LastEdited".to_string(), date("LastEdited")),
                ("i18n_singular_name".to_string(), Value::text(crate::controllers::cms_main::i18n_singular_name(r.engine, &page.class_name))),
                ("RelativeLink".to_string(), Value::text(relative)),
                ("AbsoluteLink".to_string(), Value::text(absolute)),
                ("MetaDescription".to_string(), get("MetaDescription").as_str().map(Value::text).unwrap_or(Value::Null)),
                // `$item instanceof Page`
                ("IsPage".to_string(), Value::Bool(page.class_name != crate::controllers::cms_main::SITE_TREE)),
                ("IsPublished".to_string(), Value::Bool(page.live_version.is_some())),
                ("IsModifiedOnDraft".to_string(), Value::Bool(page.live_version.is_some_and(|v| v != page.version))),
            ];
            Some(Rc::new(ContentRecord { id: page.id, class_name: page.class_name.clone(), fields, flags: page.status_flags(r.engine) }) as Rc<dyn GridRecord>)
        })
        .collect()
}
