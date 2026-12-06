//! `SilverStripe\VersionedAdmin\Navigator\SilverStripeNavigatorItem_StageLink` – the draft state.

use std::rc::Rc;

use admin::navigator::silver_stripe_navigator_item::{is_archived, NavigatorContext, NavigatorRecord, SilverStripeNavigatorItem};
use framework::control::join_links;
use framework::orm::Stage;
use framework::view::Engine;

/// The PHP class name of the navigator item.
pub const CLASS: &str = "SilverStripe\\VersionedAdmin\\Navigator\\SilverStripeNavigatorItem_StageLink";

/// `SilverStripeNavigatorItem_StageLink`.
pub struct SilverStripeNavigatorItemStageLink {
    /// The record the navigator is shown for.
    pub record: Rc<dyn NavigatorRecord>,
    /// The reading state of the request (stage, archive date, CMS or front end).
    pub ctx: Rc<NavigatorContext>,
}

impl SilverStripeNavigatorItemStageLink {
    /// The navigator item for `record`.
    pub fn create(record: Rc<dyn NavigatorRecord>, ctx: Rc<NavigatorContext>) -> Box<dyn SilverStripeNavigatorItem> {
        Box::new(SilverStripeNavigatorItemStageLink { record, ctx })
    }

    /// showStageLink()
    pub fn show_stage_link(&self) -> bool {
        self.record.config_flag("show_stage_link")
    }

    /// getDraftPage() exists
    fn has_draft_page(&self) -> bool {
        self.record.stage_preview_link(Stage::Draft).is_some()
    }
}

impl SilverStripeNavigatorItem for SilverStripeNavigatorItemStageLink {
    fn class(&self) -> &'static str {
        CLASS
    }
    fn get_priority(&self) -> i64 {
        20
    }
    fn get_title(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.TITLE"), "Draft")
    }
    fn get_link(&self) -> Option<String> {
        let link = self.record.preview_link().filter(|l| !l.is_empty())?;
        let date = self.ctx.archived_date.as_ref().map(|d| format!("?archiveDate={d}"));
        Some(join_links(&[&link, "?stage=Stage", date.as_deref().unwrap_or("")]))
    }
    fn can_view(&self) -> bool {
        self.record.has_versioned()
            && self.show_stage_link()
            && self.record.has_stages()
            && self.has_draft_page()
            && self.get_link().is_some_and(|l| !l.is_empty())
    }
    fn is_active(&self) -> bool {
        self.ctx.stage == Some(Stage::Draft) && !is_archived(self.record.as_ref())
    }
}
