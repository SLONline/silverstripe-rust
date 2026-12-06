//! `SilverStripe\Reports\SiteWideContentReport\Extensions\SitewideContentTaxonomy` – the "Tags" print column of
//! the pages report when silverstripe/taxonomy is installed and pages have the tag relation

use std::rc::Rc;

use framework::forms::grid_field::grid_field_data_columns::ColumnCallback;
use framework::view::render::Renderer;

use crate::site_wide_content_report::reports::sitewide_content_report::{col, Column, CLASS_NAME};

/// The PHP class name of SitewideContentTaxonomy.
pub const CLASS: &str = "SilverStripe\\Reports\\SiteWideContentReport\\Extensions\\SitewideContentTaxonomy";

/// `tag_field` config
pub const TAG_FIELD: &str = "Terms";

/// `SitewideContentTaxonomy` (Extension of SitewideContentReport).
pub struct SitewideContentTaxonomy;

impl SitewideContentTaxonomy {
    /// updateColumns(): the print-only Terms column of the pages
    pub(crate) fn update_columns(item_type: &str, columns: &mut Vec<Column>, r: &Renderer) {
        if item_type != "Pages" {
            return;
        }
        // Check if pages has the tags field
        if !Self::enabled() {
            return;
        }
        // `$record->$field()->column('Name')`, imploded: the page records carry the names as the field
        let datasource: ColumnCallback = Rc::new(|item, _c, _r| item.field(TAG_FIELD));
        let title = r.engine.translate(&format!("{CLASS_NAME}.Tags"), "Tags");
        columns.retain(|c| c.source != "Terms");
        columns.push(Column { print_only: true, datasource: Some(datasource), ..col("Terms", title) });
    }

    /// enabled(): TaxonomyTerm exists (silverstripe/taxonomy) and Page has the tag relation; no page class
    /// of this project declares one
    pub fn enabled() -> bool {
        if !framework::default_base_path().join("vendor/silverstripe/taxonomy/composer.json").is_file() {
            return false;
        }
        framework::orm::data_object_schema::DataObjectSchema::spec("Page").is_some_and(|s| s.many_many.iter().any(|(n, _)| *n == TAG_FIELD))
    }
}
