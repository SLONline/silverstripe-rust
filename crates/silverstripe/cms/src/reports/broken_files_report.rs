//! `SilverStripe\CMS\Reports\BrokenFilesReport` (cms/code/Reports/BrokenFilesReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use ::reports::report::{count, no_description, ReportClass};

use super::{REDIRECTOR_PAGE, VIRTUAL_PAGE};

/// The PHP class name of BrokenFilesReport.
pub const CLASS_NAME: &str = "SilverStripe\\CMS\\Reports\\BrokenFilesReport";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass { class: CLASS_NAME, title, description: no_description, count: get_count, columns: super::title_link_columns, source_records, sortable: super::SITE_TREE_SORTABLE, group: Some(group), ..ReportClass::BASE };

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.BROKENFILES"), "Pages with broken files")
}

/// sourceRecords(): draft pages (not virtual or redirector pages) with HasBrokenFile
fn where_params() -> Vec<PhpValue> {
    vec![PhpValue::str(VIRTUAL_PAGE), PhpValue::str(REDIRECTOR_PAGE)]
}

const WHERE: &str = "`ClassName` NOT IN (?, ?) AND `HasBrokenFile` = 1";

fn get_count(st: &AdminRequest) -> i64 {
    count(st, &format!("SELECT COUNT(*) FROM `SiteTree` WHERE {WHERE}"), &where_params())
}

/// sourceRecords()
fn source_records(st: &AdminRequest, _params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    super::page_records(st, WHERE, &where_params(), "`Sort` ASC", r)
}

/// group()
fn group(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.BrokenLinksGroupTitle"), "Broken links reports")
}
