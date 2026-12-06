//! `SilverStripe\CMS\Controllers\SilverStripeNavigatorItem_CMSLink` – the link to the record in the CMS.

use std::rc::Rc;

use admin::navigator::silver_stripe_navigator_item::{NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};
use framework::view::Engine;

/// The PHP class name of SilverStripeNavigatorItem_CMSLink.
pub const CLASS: &str = "SilverStripe\\CMS\\Controllers\\SilverStripeNavigatorItem_CMSLink";

/// `SilverStripe\CMS\Controllers\SilverStripeNavigatorItem_CMSLink`
pub struct SilverStripeNavigatorItemCMSLink {
    /// The record.
    pub record: Rc<dyn NavigatorRecord>,
    /// The request context.
    pub ctx: Rc<NavigatorContext>,
}

impl SilverStripeNavigatorItemCMSLink {
    /// The item for the record (boxed for the item list).
    pub fn create(record: Rc<dyn NavigatorRecord>, ctx: Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem> {
        Box::new(SilverStripeNavigatorItemCMSLink { record, ctx })
    }
}

impl SilverStripeNavigatorItem for SilverStripeNavigatorItemCMSLink {
    fn class(&self) -> &'static str {
        CLASS
    }
    fn get_priority(&self) -> i64 {
        10
    }
    fn get_title(&self, e: &Engine) -> String {
        e.translate("SilverStripe\\CMS\\Controllers\\ContentController.CMS", "CMS")
    }
    fn get_link(&self) -> Option<String> {
        self.record.cms_edit_link()
    }
    fn is_active(&self) -> bool {
        self.ctx.in_admin
    }
    fn can_view(&self) -> bool {
        // Don't show in CMS
        !self.ctx.in_admin
            // Don't follow redirects in preview, they break the CMS editing form
            && !self.record.is_redirector_page()
    }
}
