//! `SilverStripe\CMS\Reports\BrokenLinksReport` (cms/code/Reports/BrokenLinksReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::control::join_links;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::field_list::FieldList;
use framework::forms::form::Form;
use framework::forms::form_field::{rc, Props};
use framework::forms::grid_field::grid_field::GridRecord;
use framework::forms::grid_field::grid_field_data_columns::Formatter;
use framework::forms::FormField;
use framework::php_serialize::{Key, PhpValue};
use framework::view::dbfield::parse_date;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};
use ::reports::report::{count, no_description, ReportClass, ReportColumn};

use super::{PageRecord, REDIRECTOR_PAGE, VIRTUAL_PAGE};
use crate::controllers::cms_main_tree;

/// The PHP class name of BrokenLinksReport.
pub const CLASS_NAME: &str = "SilverStripe\\CMS\\Reports\\BrokenLinksReport";

/// sourceRecords() returns an ArrayList: every column sorts
const SORTABLE: &[&str] = &["Title", "LastEdited", "BrokenReason", "AbsoluteLink"];

/// The report class definition.
pub static CLASS: ReportClass = ReportClass {
    class: CLASS_NAME,
    title,
    description: no_description,
    count: get_count,
    can_view: None,
    columns,
    source_records,
    sortable: SORTABLE,
    parameter_fields: Some(parameter_fields),
    ..ReportClass::BASE
};

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.BROKENLINKS"), "Broken links report")
}

/// sourceRecords(): published pages with a broken link or file (virtual and redirector pages
/// only for a broken link)
fn get_count(st: &AdminRequest) -> i64 {
    count(
        st,
        "SELECT COUNT(*) FROM `SiteTree_Live` WHERE (`HasBrokenLink` = 1 OR `HasBrokenFile` = 1) AND (`ClassName` NOT IN (?, ?) OR `HasBrokenLink` = 1)",
        &[PhpValue::str(VIRTUAL_PAGE), PhpValue::str(REDIRECTOR_PAGE)],
    )
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// The reason of a broken record and its codes
fn reason(class: &str, link: bool, file: bool, r: &Renderer) -> Option<(String, Vec<&'static str>)> {
    let t = |k: &str, d: &str| r.engine.translate(&format!("{CLASS_NAME}.{k}"), d);
    if class == VIRTUAL_PAGE {
        return link.then(|| (t("VirtualPageNonExistent", "virtual page pointing to non-existent page"), vec!["VPBROKENLINK"]));
    }
    if class == REDIRECTOR_PAGE {
        return link.then(|| (t("RedirectorNonExistent", "redirector page pointing to non-existent page"), vec!["RPBROKENLINK"]));
    }
    match (link, file) {
        (true, true) => Some((t("HasBrokenLinkAndFile", "has broken link and file"), vec!["BROKENFILE", "BROKENLINK"])),
        (true, false) => Some((t("HasBrokenLink", "has broken link"), vec!["BROKENLINK"])),
        (false, true) => Some((t("HasBrokenFile", "has broken file"), vec!["BROKENFILE"])),
        _ => None,
    }
}

/// sourceRecords($params, $sort, $limit)
fn source_records(st: &AdminRequest, params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let is_live = param(params, "CheckSite").is_none_or(|s| s == "Published");
    let table = if is_live { "SiteTree_Live" } else { "SiteTree" };
    let sql = format!("SELECT `ID`, `ClassName`, `HasBrokenLink`, `HasBrokenFile`, `LastEdited` FROM `{table}` WHERE `HasBrokenLink` = 1 OR `HasBrokenFile` = 1 ORDER BY `Sort` ASC");
    let rows = st.store.prepared(&sql, &[]).unwrap_or_default();
    let base = st.req.absolute_base_url();
    let mut out: Vec<Rc<dyn GridRecord>> = vec![];
    for row in rows {
        let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
        let int = |k: &str| get(k).as_int().or_else(|| get(k).as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
        let class = get("ClassName").as_str().unwrap_or("").to_string();
        let Some((reason, codes)) = reason(&class, int("HasBrokenLink") != 0, int("HasBrokenFile") != 0, r) else { continue };
        if let Some(want) = param(params, "Reason").filter(|w| !w.is_empty()) {
            if !codes.contains(&want) {
                continue;
            }
        }
        let Some(page) = cms_main_tree::page(&st.store, int("ID")) else { continue };
        // AbsoluteLink() of a record read from the live stage carries `?stage=Live`
        let mut absolute = framework::control::absolute_url(&base, &super::relative_link(st, &page));
        if is_live {
            absolute.push_str("?stage=Live");
        }
        let last_edited = get("LastEdited").as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
        out.push(Rc::new(PageRecord {
            cms_edit_link: super::cms_edit_link(st, page.id),
            flags: page.status_flags(r.engine),
            extra: vec![
                ("LastEdited".into(), last_edited),
                ("BrokenReason".into(), Value::text(reason)),
                ("AbsoluteLink".into(), Value::text(absolute)),
            ],
            page,
        }));
    }
    out
}

/// columns()
fn columns(st: &AdminRequest, r: &Renderer) -> Vec<ReportColumn> {
    let t = |k: &str, d: &str| r.engine.translate(&format!("{CLASS_NAME}.{k}"), d);
    let draft = st.get_var("filters[CheckSite]").as_deref() == Some("Draft");
    let date_title = if draft { t("ColumnDateLastModified", "Date last modified") } else { t("ColumnDateLastPublished", "Date last published") };
    let hover = t("HoverTitleEditPage", "Edit page");
    let title_format: Formatter =
        Rc::new(move |value, item, _r| format!("<a href=\"{}\" title=\"{hover}\">{value}</a>", join_links(&["admin/pages/edit/show", &item.id().to_string()])));
    // `$item->getAbsoluteLiveLink` is read as a property: always null
    let link_format: Formatter = Rc::new(|_value, item, r| {
        let stage_link = raw2xml(&item.field("AbsoluteLink").raw(r));
        format!("{stage_link} <a href=\"{}\">(draft)</a>", join_links(&[&stage_link, "?stage=Stage"]))
    });
    vec![
        ReportColumn::new("Title", &t("PageName", "Page name")).formatting(title_format),
        ReportColumn::new("LastEdited", &date_title).casting("DBDatetime->Full"),
        ReportColumn::new("BrokenReason", &t("ColumnProblemType", "Problem type")),
        ReportColumn::new("AbsoluteLink", &t("ColumnURL", "URL")).formatting(link_format),
    ]
}

fn source(pairs: &[(&str, String)]) -> PhpValue {
    PhpValue::Array(pairs.iter().map(|(k, v)| (Key::Str(k.to_string()), PhpValue::str(v.as_str()))).collect())
}

/// parameterFields(), named `filters[...]` with `no-change-track`
fn parameter_fields(_st: &AdminRequest, params: &[(String, String)], r: &Renderer) -> Vec<FormField> {
    let t = |k: &str, d: &str| r.engine.translate(&format!("{CLASS_NAME}.{k}"), d);
    let value = |n: &str| param(params, n).map(PhpValue::str).unwrap_or(PhpValue::Null);
    let check_site = DropdownField::new(
        "CheckSite",
        Some(PhpValue::str(t("CheckSite", "Check site"))),
        source(&[("Published", t("CheckSiteDropdownPublished", "Published Site")), ("Draft", t("CheckSiteDropdownDraft", "Draft Site"))]),
        value("CheckSite"),
    );
    let reason = DropdownField::new(
        "Reason",
        Some(PhpValue::str(t("ReasonDropdown", "Problem to check"))),
        source(&[
            ("", t("Any", "Any")),
            ("BROKENFILE", t("ReasonDropdownBROKENFILE", "Broken file")),
            ("BROKENLINK", t("ReasonDropdownBROKENLINK", "Broken link")),
            ("VPBROKENLINK", t("ReasonDropdownVPBROKENLINK", "Virtual page pointing to non-existent page")),
            ("RPBROKENLINK", t("ReasonDropdownRPBROKENLINK", "Redirector page pointing to non-existent page")),
        ]),
        value("Reason"),
    );
    let fields: Vec<_> = [check_site, reason]
        .into_iter()
        .map(|f| {
            let f = rc(f);
            {
                let mut b = f.borrow_mut();
                let name = format!("filters[{}]", b.get_name());
                b.set_name(&name);
                b.base_mut().add_extra_class("no-change-track");
            }
            f
        })
        .collect();
    // the fields belong to the EditForm (their IDs)
    let list = FieldList::new(fields.clone());
    let _form = Form::new(&["SilverStripe\\Forms\\Form"], "EditForm", Some(list), None, None, None);
    fields.iter().map(|f| FormField::literal("", &f.borrow().field_holder(r, Props::new()))).collect()
}
