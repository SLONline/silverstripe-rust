//! `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_StatusDeletedPages`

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

/// The PHP class name of CMSSiteTreeFilter_StatusDeletedPages.
pub const CLASS: &str = "SilverStripe\\CMS\\Controllers\\CMSSiteTreeFilter_StatusDeletedPages";

/// `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_StatusDeletedPages`
pub struct CMSSiteTreeFilterStatusDeletedPages;

impl CMSSiteTreeFilter for CMSSiteTreeFilterStatusDeletedPages {
    fn class(&self) -> &'static str {
        CLASS
    }

    /// title()
    fn title(&self, t: &Translator) -> String {
        t.t(&format!("{CLASS}.Title"), "Archived pages", &[])
    }

    /// getFilteredPages()
    fn get_filtered_pages(&self, list: DataList) -> DataList {
        update_list_to_only_include_archived(list)
    }
}
