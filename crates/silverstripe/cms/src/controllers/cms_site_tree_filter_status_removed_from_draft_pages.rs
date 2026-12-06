//! `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_StatusRemovedFromDraftPages`

#[allow(unused_imports)]
use framework::orm::data_list::DataList;
#[allow(unused_imports)]
use framework::orm::data_object_schema::DataObjectSchema;
#[allow(unused_imports)]
use framework::orm::Stage;
use framework::view::i18n::Translator;
#[allow(unused_imports)]
use versioned::versioned::{update_list_to_also_include_deleted, update_list_to_also_include_stage, update_list_to_only_include_archived};

use super::cms_site_tree_filter::CMSSiteTreeFilter;
#[allow(unused_imports)]
use crate::model::site_tree::CLASS as SITE_TREE;

/// The PHP class name of CMSSiteTreeFilter_StatusRemovedFromDraftPages.
pub const CLASS: &str = "SilverStripe\\CMS\\Controllers\\CMSSiteTreeFilter_StatusRemovedFromDraftPages";

/// `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_StatusRemovedFromDraftPages`
pub struct CMSSiteTreeFilterStatusRemovedFromDraftPages;

impl CMSSiteTreeFilter for CMSSiteTreeFilterStatusRemovedFromDraftPages {
    fn class(&self) -> &'static str {
        CLASS
    }

    /// title()
    fn title(&self, t: &Translator) -> String {
        t.t(&format!("{CLASS}.Title"), "Live but removed from draft", &[])
    }

    /// getFilteredPages()
    fn get_filtered_pages(&self, list: DataList) -> DataList {
        // pages removed from draft but still live
        list.set_data_query_param("Versioned.mode", "stage_unique").set_data_query_param("Versioned.stage", Stage::Live.name())
    }
}
