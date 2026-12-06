//! `SilverStripe\CMS\Controllers\CMSSiteTreeFilter` – a status filter of the CMS page search
//! (the FilterClass of SiteTreeSearchContext).

use framework::orm::data_list::DataList;
use framework::view::i18n::Translator;

use super::{
    cms_site_tree_filter_changed_pages::CMSSiteTreeFilterChangedPages, cms_site_tree_filter_deleted_pages::CMSSiteTreeFilterDeletedPages,
    cms_site_tree_filter_published_pages::CMSSiteTreeFilterPublishedPages, cms_site_tree_filter_search::CMSSiteTreeFilterSearch,
    cms_site_tree_filter_status_deleted_pages::CMSSiteTreeFilterStatusDeletedPages,
    cms_site_tree_filter_status_draft_pages::CMSSiteTreeFilterStatusDraftPages,
    cms_site_tree_filter_status_removed_from_draft_pages::CMSSiteTreeFilterStatusRemovedFromDraftPages,
};

/// The PHP class name of CMSSiteTreeFilter.
pub const CLASS: &str = "SilverStripe\\CMS\\Controllers\\CMSSiteTreeFilter";

/// `SilverStripe\CMS\Controllers\CMSSiteTreeFilter`: a filter of the page tree.
pub trait CMSSiteTreeFilter {
    /// The PHP class name of the filter.
    fn class(&self) -> &'static str;
    /// title()
    fn title(&self, t: &Translator) -> String;
    /// getFilteredPages()
    fn get_filtered_pages(&self, list: DataList) -> DataList;
}

/// ClassInfo::subclassesFor(CMSSiteTreeFilter::class) without the abstract class: class manifest
/// order (by class name, case-insensitively)
fn subclasses() -> Vec<Box<dyn CMSSiteTreeFilter>> {
    vec![
        Box::new(CMSSiteTreeFilterChangedPages),
        Box::new(CMSSiteTreeFilterDeletedPages),
        Box::new(CMSSiteTreeFilterPublishedPages),
        Box::new(CMSSiteTreeFilterSearch),
        Box::new(CMSSiteTreeFilterStatusDeletedPages),
        Box::new(CMSSiteTreeFilterStatusDraftPages),
        Box::new(CMSSiteTreeFilterStatusRemovedFromDraftPages),
    ]
}

/// the filter of a class name (Injector::create($filterClass))
pub fn by_class(class: &str) -> Option<Box<dyn CMSSiteTreeFilter>> {
    subclasses().into_iter().find(|f| f.class().eq_ignore_ascii_case(class.trim_start_matches('\\')))
}

/// get_all_filters(): class => title, "All pages" first, the others sorted by title (strcasecmp,
/// uasort keeps the order of equal titles)
pub fn get_all_filters(t: &Translator) -> Vec<(String, String)> {
    let mut map: Vec<(String, String)> = subclasses().iter().map(|f| (f.class().to_string(), f.title(t))).collect();
    let search = CMSSiteTreeFilterSearch.title(t);
    map.sort_by(|(_, a), (_, b)| {
        if *a == search {
            std::cmp::Ordering::Less
        } else if *b == search {
            std::cmp::Ordering::Greater
        } else {
            a.to_lowercase().cmp(&b.to_lowercase())
        }
    });
    map
}
