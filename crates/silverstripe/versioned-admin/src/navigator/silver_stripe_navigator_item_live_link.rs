//! `SilverStripe\VersionedAdmin\Navigator\SilverStripeNavigatorItem_LiveLink` – the published state.

use std::rc::Rc;

use admin::navigator::silver_stripe_navigator_item::{is_archived, NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};
use framework::control::join_links;
use framework::orm::Stage;
use framework::view::Engine;

/// The PHP class name of the navigator item.
pub const CLASS: &str = "SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_LiveLink";

/// `SilverStripeNavigatorItem_LiveLink`.
pub struct SilverStripeNavigatorItemLiveLink {
    /// The record the navigator is shown for.
    pub record: Rc<dyn NavigatorRecord>,
    /// The reading state of the request (stage, archive date, CMS or front end).
    pub ctx: Rc<NavigatorContext>,
}

impl SilverStripeNavigatorItemLiveLink {
    /// The navigator item for `record`.
    pub fn create(record: Rc<dyn NavigatorRecord>, ctx: Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem> {
        Box::new(SilverStripeNavigatorItemLiveLink { record, ctx })
    }

    /// showLiveLink()
    pub fn show_live_link(&self) -> bool {
        self.record.config_flag("show_live_link")
    }
}

impl SilverStripeNavigatorItem for SilverStripeNavigatorItemLiveLink {
    fn class(&self) -> &'static str {
        CLASS
    }
    fn get_priority(&self) -> i64 {
        30
    }
    fn get_title(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.TITLE"), "Published")
    }
    /// getLink(): the PreviewLink() of the live record
    fn get_link(&self) -> Option<String> {
        let link = self.record.stage_preview_link(Stage::Live)?.filter(|l| !l.is_empty())?;
        Some(join_links(&[&link, "?stage=Live"]))
    }
    fn can_view(&self) -> bool {
        self.record.has_versioned()
            && self.show_live_link()
            && self.record.has_stages()
            && self.record.stage_preview_link(Stage::Live).is_some()
            && self.get_link().is_some_and(|l| !l.is_empty())
    }
    fn is_active(&self) -> bool {
        (self.ctx.stage.is_none() || self.ctx.stage == Some(Stage::Live)) && !is_archived(self.record.as_ref())
    }
}
