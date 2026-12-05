//! `SilverStripe\VersionedAdmin\Extensions\SiteTreeArchiveExtension` (versioned-admin) – the parts that act on
//! the CMS fields of a page: updateCMSFields() points the URL segment field at the archived page.
//!
//! It lives in the cms crate because it needs the SiteTree record (versioned-admin does not depend on cms).
//! Not ported here: the ArchiveViewProvider list of ArchiveAdmin (getArchiveField()).

use framework::control::join_links;
use framework::forms::field_list::FieldList;

use super::site_tree_cms_fields::SiteTreeRecord;
use super::SiteTreeStore;
use crate::forms::site_tree_url_segment_field::SiteTreeURLSegmentField;
use crate::view::PageData;

/// updateCMSFields(): an archived record's URL segment field links to its archived version
pub fn update_cms_fields(record: &SiteTreeRecord, fields: &FieldList) {
    if !record.is_archived() {
        return;
    }
    let Some(field) = fields.data_field_by_name("URLSegment") else { return };
    let mut f = field.borrow_mut();
    let Some(url_segment) = f.downcast_mut::<SiteTreeURLSegmentField>() else { return };
    // SilverStripeNavigatorItem_ArchiveLink::getArchiveDate(): the LastEdited of the latest version
    let Some(archive_date) = record.draft.last_edited.clone().filter(|d| !d.is_empty()) else { return };
    let parent_link = get_parent_link(record);
    url_segment.set_url_prefix(&join_links(&[&format!("{}/", record.absolute_base), parent_link.as_deref().unwrap_or("")]));
    url_segment.set_url_suffix(&format!("?archiveDate={archive_date}"));
}

/// getParentLink(): the relative link of the record's parent, from its latest version when the parent was
/// archived as well (the fallback of SiteTree::RelativeLink())
fn get_parent_link(record: &SiteTreeRecord) -> Option<String> {
    let parent_id = record.draft.parent_id;
    if parent_id == 0 || !crate::model::site_tree::NESTED_URLS {
        return None;
    }
    let store = &record.st.store;
    let parent = store.page_by_id(parent_id).or_else(|| store.latest_version(parent_id))?;
    Some(PageData::relative_link(store, &parent, Some("")))
}
