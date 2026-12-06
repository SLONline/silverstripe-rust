//! `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_ChangedPages`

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

/// The PHP class name of CMSSiteTreeFilter_ChangedPages.
pub const CLASS: &str = "SilverStripe\\CMS\\Controllers\\CMSSiteTreeFilter_ChangedPages";

/// `SilverStripe\CMS\Controllers\CMSSiteTreeFilter_ChangedPages`
pub struct CMSSiteTreeFilterChangedPages;

impl CMSSiteTreeFilter for CMSSiteTreeFilterChangedPages {
    fn class(&self) -> &'static str {
        CLASS
    }

    /// title()
    fn title(&self, t: &Translator) -> String {
        t.t(&format!("{CLASS}.Title"), "Modified pages", &[])
    }

    /// getFilteredPages()
    fn get_filtered_pages(&self, list: DataList) -> DataList {
        let table = DataObjectSchema::table_name(SITE_TREE);
        let live_table = format!("{table}_Live");
        let list = update_list_to_also_include_stage(list, Stage::Draft);
        list.left_join(&live_table, &format!("\"{live_table}\".\"ID\" = \"{table}\".\"ID\""), None)
            .where_(&format!("\"{table}\".\"Version\" <> \"{live_table}\".\"Version\""), vec![])
    }
}
