//! `SilverStripe\CMS\Controllers\ModelAsController` – finds the SiteTree record for the first URL
//! segment and the ContentController subclass that handles it.

use std::rc::Rc;

use framework::orm::DataStore;

use crate::model::{SiteTree, SiteTreeStore};

/// `SilverStripe\CMS\Controllers\ModelAsController`
pub struct ModelAsController;

impl ModelAsController {
    /// getNestedController() + ContentController::handleRequest()'s child lookup for the remaining
    /// segments (nested_urls). A segment that is no child page would be an action – ContentController
    /// has no public actions besides `index`, so that is a 404 (None).
    pub fn get_nested_controller(store: &DataStore, segments: &[&str]) -> Option<Rc<SiteTree>> {
        let mut page = store.page_by_segment(segments.first()?, 0)?;
        for seg in &segments[1..] {
            page = store.page_by_segment(seg, page.id)?;
        }
        Some(page)
    }

    /// controller_for(): SiteTree::getControllerName() and its class ancestry (up to Controller).
    /// A VirtualPage uses the controller of the page it copies.
    pub fn controller_for(page: &SiteTree) -> Vec<&'static str> {
        const CC: &str = "SilverStripe\\CMS\\Controllers\\ContentController";
        const C: &str = "SilverStripe\\Control\\Controller";
        let class = page.copy_source.as_ref().map(|s| s.class_name.as_str()).unwrap_or(page.class_name.as_str());
        match class {
            "SilverStripe\\ErrorPage\\ErrorPage" => vec!["SilverStripe\\ErrorPage\\ErrorPageController", "PageController", CC, C],
            "SilverStripe\\CMS\\Model\\RedirectorPage" => {
                vec![crate::model::redirector_page_controller::CLASS, "PageController", CC, C]
            }
            "SilverStripe\\CMS\\Model\\SiteTree" => vec![CC, C],
            _ => vec!["PageController", CC, C],
        }
    }
}
