//! `SilverStripe\CMS\Reports\BrokenVirtualPagesReport` (cms/code/Reports/BrokenVirtualPagesReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use ::reports::report::{count, no_description, ReportClass};

use super::VIRTUAL_PAGE;

/// The PHP class name of BrokenVirtualPagesReport.
pub const CLASS_NAME: &str = "SilverStripe\\CMS\\Reports\\BrokenVirtualPagesReport";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass { class: CLASS_NAME, title, description: no_description, count: get_count, columns: super::title_link_columns, source_records, sortable: super::SITE_TREE_SORTABLE, group: Some(group), ..ReportClass::BASE };

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.BROKENVIRTUALPAGES"), "VirtualPages pointing to deleted pages")
}

/// sourceRecords(): draft virtual pages with HasBrokenLink
fn where_params() -> Vec<PhpValue> {
    vec![PhpValue::str(VIRTUAL_PAGE)]
}

const WHERE: &str = "`ClassName` = ? AND `HasBrokenLink` = 1";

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
