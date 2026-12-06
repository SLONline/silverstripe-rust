//! `SilverStripe\Reports\ExternalLinks\Reports\BrokenExternalLinksReport` – the broken links of the latest
//! check. Without symbiote/silverstripe-queuedjobs canView() is false: the report is not listed and its
//! URL is a permission failure.

use std::any::Any;
use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use admin::left_and_main::LeftAndMain;
use framework::core::convert::{raw2att, raw2xml};
use framework::forms::grid_field::grid_field::GridRecord;
use framework::forms::grid_field::grid_field_data_columns::Formatter;
use framework::forms::FormField;
use framework::orm::data_object::DataObject;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::external_links::model::broken_external_link::{self, BrokenExternalLink};
use crate::external_links::model::broken_external_page_track_status::BrokenExternalPageTrackStatus;
use crate::report::{ReportClass, ReportColumn};

/// The PHP class name of BrokenExternalLinksReport.
pub const CLASS_NAME: &str = "SilverStripe\\Reports\\ExternalLinks\\Reports\\BrokenExternalLinksReport";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass {
    class: CLASS_NAME,
    title,
    count: get_count,
    can_view: Some(can_view),
    columns,
    source_records,
    cms_fields_override: Some(get_cms_fields),
    ..ReportClass::BASE
};

/// title()
fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.EXTERNALBROKENLINKS"), "External broken links report")
}

/// ModuleManifest::moduleExists()
fn module_exists(module: &str) -> bool {
    framework::default_base_path().join("vendor").join(module).join("composer.json").is_file()
}

/// canView(): needs symbiote/silverstripe-queuedjobs, then Report::canView()
fn can_view(st: &AdminRequest) -> bool {
    if !module_exists("symbiote/silverstripe-queuedjobs") {
        return false;
    }
    st.member.as_deref().is_some_and(|m| m.has_permission(&["CMS_ACCESS_LeftAndMain", "CMS_ACCESS_ReportAdmin"]))
}

/// columns() (getColumns() is its alias for the CSV export)
fn columns(_st: &AdminRequest, _r: &Renderer) -> Vec<ReportColumn> {
    let link: Formatter = Rc::new(|_value, item, r| {
        let link = item.field("Link").raw(r);
        format!("<a target=\"_blank\" href=\"{}\">{}</a>", raw2att(&link), raw2xml(&link))
    });
    let page: Formatter = Rc::new(|_value, item, _r| {
        let rec = item.as_any().downcast_ref::<BrokenLinkRecord>();
        let (edit_link, page_title) = rec.map(|r| (r.page_edit_link.clone(), r.page_title.clone())).unwrap_or_default();
        format!("<a href=\"{}\">{}</a>", raw2att(&edit_link), raw2xml(&page_title))
    });
    vec![
        ReportColumn::new("Created", "Checked"),
        ReportColumn::new("Link", "External Link").formatting(link),
        ReportColumn::new("HTTPCodeDescription", "HTTP Error Code"),
        ReportColumn::new("Title", "Page link is on").formatting(page),
    ]
}

/// A BrokenExternalLink of the report with its Page()
pub struct BrokenLinkRecord {
    /// The ID of the BrokenExternalLink.
    pub id: i64,
    /// The fields of the record (the report columns).
    pub fields: Vec<(String, Value)>,
    /// Page()->CMSEditLink()
    pub page_edit_link: String,
    /// Page()->Title
    pub page_title: String,
}

impl GridRecord for BrokenLinkRecord {
    fn id(&self) -> i64 {
        self.id
    }

    fn class_name(&self) -> String {
        broken_external_link::CLASS.to_string()
    }

    fn field(&self, name: &str) -> Value {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(Value::Null)
    }

    /// BrokenExternalLink::canEdit()
    fn can_edit(&self) -> bool {
        BrokenExternalLink::can_edit(None)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// sourceRecords(): the broken links of the latest track whose page is not archived
/// (`$track->BrokenLinks()->exclude('Track.Page.ID', null)`)
fn source_links(st: &AdminRequest) -> Vec<DataObject> {
    let ds = &st.store;
    let Ok(Some(track)) = BrokenExternalPageTrackStatus::get_latest(ds) else { return vec![] };
    let sql = "SELECT \"BrokenExternalLink\".\"ID\" FROM \"BrokenExternalLink\" \
         LEFT JOIN \"BrokenExternalPageTrack\" AS \"Track\" ON \"Track\".\"ID\" = \"BrokenExternalLink\".\"TrackID\" \
         LEFT JOIN \"SiteTree\" AS \"Track_Page\" ON \"Track_Page\".\"ID\" = \"Track\".\"PageID\" \
         WHERE (\"BrokenExternalLink\".\"StatusID\" = ?) AND (\"Track_Page\".\"ID\" IS NOT NULL)";
    let ids: Vec<i64> = ds
        .prepared(sql, &[PhpValue::Int(track.id())])
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| row.into_iter().next().map(|(_, v)| v.to_int()))
        .collect();
    ids.into_iter().filter_map(|id| DataObject::get_by_id(ds, broken_external_link::CLASS, id).ok().flatten()).collect()
}

fn get_count(st: &AdminRequest) -> i64 {
    source_links(st).len() as i64
}

fn source_records(st: &AdminRequest, _params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let ds = &st.store;
    source_links(st)
        .into_iter()
        .map(|link| {
            let page = BrokenExternalLink::page(ds, &link).ok().flatten();
            let page_title = page.as_ref().and_then(|p| p.get_field_in(ds, "Title").ok()).map(|v| v.to_php_string()).unwrap_or_default();
            let page_edit_link = page
                .as_ref()
                .map(|p| framework::control::absolute_url(&st.req.absolute_base_url(), &format!("admin/pages/edit/show/{}", p.id())))
                .unwrap_or_default();
            let text = |k: &str| Value::text(link.get_field(k).to_php_string());
            let fields = vec![
                ("ID".to_string(), Value::Int(link.id())),
                ("Created".to_string(), text("Created")),
                ("Link".to_string(), text("Link")),
                ("HTTPCode".to_string(), Value::Int(link.get_field("HTTPCode").to_int())),
                ("HTTPCodeDescription".to_string(), Value::text(BrokenExternalLink::get_http_code_description(&link, r.engine))),
                // DataObject::getTitle(): no Title field
                ("Title".to_string(), Value::text(format!("#{}", link.id()))),
            ];
            Rc::new(BrokenLinkRecord { id: link.id(), fields, page_edit_link, page_title }) as Rc<dyn GridRecord>
        })
        .collect()
}

/// getCMSFields(): the report fields, the "Create new report" button and the progress paragraph
fn get_cms_fields(report: &'static ReportClass, lam: &Rc<LeftAndMain>, form_action: &str, r: &Renderer) -> Vec<FormField> {
    {
        let mut req = r.requirements.borrow_mut();
        req.css("silverstripe/reports: client/dist/styles/BrokenExternalLinksReport.css", None);
        req.javascript("silverstripe/reports: client/dist/js/BrokenExternalLinksReport.js");
    }
    let mut fields = report.base_cms_fields(lam, form_action, r);
    // FormAction::create('createReport', …)->addExtraClass(…)->setUseButtonTag(true)
    let label = r.engine.translate(&format!("{CLASS_NAME}.RUNREPORT"), "Create new report");
    fields.push(FormField::literal(
        "action_createReport",
        &format!(
            "<button type=\"submit\" name=\"action_createReport\" value=\"{0}\" id=\"Form_EditForm_action_createReport\" class=\"btn action btn-primary external-links-report__create-report\">\n\t\t<span class=\"btn__title\">{0}</span>\n\t</button>",
            raw2xml(&label)
        ),
    ));
    fields.push(FormField::literal("ResultTitle", "<p class=\"external-links-report__report-progress\"></p>"));
    fields
}
