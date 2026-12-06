//! `SilverStripe\CMS\Controllers\RootURLController` – handles "/" by handing the homepage link on to
//! ModelAsController.

use std::rc::Rc;

use framework::orm::DataStore;

use crate::model::{SiteTree, SiteTreeStore, HOMEPAGE_LINK};

/// `SilverStripe\CMS\Controllers\RootURLController`
pub struct RootURLController;

impl RootURLController {
    /// default_homepage_link (no updateHomepageLink extension is installed)
    pub const DEFAULT_HOMEPAGE_LINK: &'static str = HOMEPAGE_LINK;

    /// get_homepage_link(): the URLSegment of the homepage.
    pub fn get_homepage_link() -> &'static str {
        Self::DEFAULT_HOMEPAGE_LINK
    }

    /// should_be_on_root(): not reached through "/" and RelativeLink(true) is the homepage link.
    /// RelativeLink(true) of a nested page contains its parent's segment, so only a top level page
    /// with the homepage URLSegment matches.
    pub fn should_be_on_root(page: &SiteTree, is_at_root: bool) -> bool {
        !is_at_root && page.parent_id == 0 && page.url_segment.as_deref() == Some(Self::get_homepage_link())
    }

    /// handleRequest(): the request URL becomes `<homepage link>/` and ModelAsController finds the page
    pub fn handle_request(store: &DataStore) -> (Option<Rc<SiteTree>>, String) {
        let link = Self::get_homepage_link();
        (store.page_by_segment(link, 0), link.to_string())
    }
}
