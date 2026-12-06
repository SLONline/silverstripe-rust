//! `SilverStripe\CMS\Reports\RecentlyEditedReport` (cms/code/Reports/RecentlyEditedReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use ::reports::report::{count, no_description, ReportClass};


/// The PHP class name of RecentlyEditedReport.
pub const CLASS_NAME: &str = "SilverStripe\\CMS\\Reports\\RecentlyEditedReport";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass { class: CLASS_NAME, title, description: no_description, count: get_count, columns: super::title_link_columns, source_records, sortable: super::SITE_TREE_SORTABLE, group: Some(group), sort: 200, ..ReportClass::BASE };

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.LAST2WEEKS"), "Pages edited in the last 2 weeks")
}

fn threshold() -> Vec<PhpValue> {
    let threshold = (framework::view::dbfield::now() - chrono::Duration::days(14)).format("%Y-%m-%d %H:%M:%S").to_string();
    vec![PhpValue::str(threshold.as_str())]
}

fn get_count(st: &AdminRequest) -> i64 {
    count(st, "SELECT COUNT(*) FROM `SiteTree` WHERE `LastEdited` > ?", &threshold())
}

/// sourceRecords(): draft pages edited in the last 14 days, the latest first
fn source_records(st: &AdminRequest, _params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    super::page_records(st, "`LastEdited` > ?", &threshold(), "`LastEdited` DESC", r)
}

/// group()
fn group(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.ContentGroupTitle"), "Content reports")
}
