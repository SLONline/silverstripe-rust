//! `SilverStripe\VersionedAdmin\Navigator\SilverStripeNavigatorItem_ArchiveLink` – the archived state.

use std::rc::Rc;

use admin::navigator::silver_stripe_navigator_item::{is_archived, NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};
use framework::control::{join_links, urlencode};
use framework::view::Engine;

/// The PHP class name of the navigator item.
pub const CLASS: &str = "SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_ArchiveLink";

/// `SilverStripeNavigatorItem_ArchiveLink`.
pub struct SilverStripeNavigatorItemArchiveLink {
    /// The record the navigator is shown for.
    pub record: Rc<dyn NavigatorRecord>,
}

impl SilverStripeNavigatorItemArchiveLink {
    /// The navigator item for `record`.
    pub fn create(record: Rc<dyn NavigatorRecord>, _ctx: Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem> {
        Box::new(SilverStripeNavigatorItemArchiveLink { record })
    }
}

impl SilverStripeNavigatorItem for SilverStripeNavigatorItemArchiveLink {
    fn class(&self) -> &'static str {
        CLASS
    }
    fn get_priority(&self) -> i64 {
        40
    }
    fn get_title(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.TITLE"), "Archived")
    }
    fn get_link(&self) -> Option<String> {
        let link = self.record.preview_link().filter(|l| !l.is_empty())?;
        Some(join_links(&[&link, &format!("?archiveDate={}", urlencode(&self.record.archive_date()))]))
    }
    fn can_view(&self) -> bool {
        self.record.has_versioned()
            && self.record.has_stages()
            && is_archived(self.record.as_ref())
            // Don't follow redirects in preview, they break the CMS editing form
            && !self.record.is_redirector_page()
            && self.get_link().is_some_and(|l| !l.is_empty())
    }
    fn is_active(&self) -> bool {
        is_archived(self.record.as_ref())
    }
}
