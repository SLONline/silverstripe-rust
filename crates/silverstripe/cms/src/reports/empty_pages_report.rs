//! `SilverStripe\CMS\Reports\EmptyPagesReport` (cms/code/Reports/EmptyPagesReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use ::reports::report::{count, no_description, ReportClass};

use super::REDIRECTOR_PAGE;

/// The PHP class name of EmptyPagesReport.
pub const CLASS_NAME: &str = "SilverStripe\\CMS\\Reports\\EmptyPagesReport";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass { class: CLASS_NAME, title, description: no_description, count: get_count, columns: super::title_link_columns, source_records, sortable: super::SITE_TREE_SORTABLE, group: Some(group), sort: 100, ..ReportClass::BASE };

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.EMPTYPAGES"), "Pages without content")
}

/// sourceRecords(): draft pages (not redirector pages) without content
fn where_params() -> Vec<PhpValue> {
    vec![PhpValue::str(REDIRECTOR_PAGE), PhpValue::str(""), PhpValue::str("<p></p>"), PhpValue::str("<p>&nbsp;</p>")]
}

const WHERE: &str = "`ClassName` != ? AND (`Content` IN (?, ?, ?) OR `Content` IS NULL)";

fn get_count(st: &AdminRequest) -> i64 {
    count(st, &format!("SELECT COUNT(*) FROM `SiteTree` WHERE {WHERE}"), &where_params())
}

/// sourceRecords()
fn source_records(st: &AdminRequest, _params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    super::page_records(st, WHERE, &where_params(), "`Title` ASC", r)
}

/// group()
fn group(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.ContentGroupTitle"), "Content reports")
}
