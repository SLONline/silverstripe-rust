//! `SilverStripe\Admin\Navigator\SilverStripeNavigatorItem_Unversioned` – the preview of a record without
//! stages.

use std::rc::Rc;

use framework::view::Engine;

use super::silver_stripe_navigator_item::{is_archived, NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};

/// The PHP class name of SilverStripeNavigatorItem_Unversioned.
pub const CLASS: &str = "SilverStripe\\Admin\\Navigator\\SilverStripeNavigatorItem_Unversioned";

/// `SilverStripe\Admin\Navigator\SilverStripeNavigatorItem_Unversioned`
pub struct SilverStripeNavigatorItemUnversioned {
    /// The record.
    pub record: Rc<dyn NavigatorRecord>,
}

impl SilverStripeNavigatorItemUnversioned {
    /// The item for the record (boxed for the item list).
    pub fn create(record: Rc<dyn NavigatorRecord>, _ctx: Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem> {
        Box::new(SilverStripeNavigatorItemUnversioned { record })
    }

    /// recordIsUnversioned(): a Versioned record without stages that is not archived counts as unversioned
    fn record_is_unversioned(&self) -> bool {
        if self.record.has_versioned() {
            return !self.record.has_stages() && !is_archived(self.record.as_ref());
        }
        true
    }
}

impl SilverStripeNavigatorItem for SilverStripeNavigatorItemUnversioned {
    fn class(&self) -> &'static str {
        CLASS
    }
    /// SilverStripeNavigatorItem.priority (not set on this class)
    fn get_priority(&self) -> i64 {
        0
    }
    fn get_title(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.PREVIEW"), "Preview")
    }
    fn get_link(&self) -> Option<String> {
        Some(self.record.preview_link().unwrap_or_default())
    }
    fn can_view(&self) -> bool {
        self.record_is_unversioned() && self.record.config_flag("show_unversioned_preview_link") && self.get_link().is_some_and(|l| !l.is_empty())
    }
    fn is_active(&self) -> bool {
        true
    }
}
