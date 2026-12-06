//! `SilverStripe\CMS\BatchActions\CMSBatchAction_Publish` – publish items in batch.

use std::rc::Rc;

use admin::cms_batch_action::CMSBatchAction;
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::view::Engine;

use super::{applicable_pages_helper, batchaction, translator, Can};

const CLASS: &str = "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Publish";

/// `SilverStripe\CMS\BatchActions\CMSBatchAction_Publish`
pub struct CMSBatchActionPublish;

impl CMSBatchAction for CMSBatchActionPublish {
    fn get_action_title(&self, engine: &Engine) -> String {
        engine.translate(&format!("{CLASS}.PUBLISH_PAGES"), "Publish")
    }

    fn run(&self, lam: &Rc<LeftAndMain>, engine: &Engine, ids: &[i64]) -> Response {
        let msg = engine.translate(&format!("{CLASS}.PUBLISHED_PAGES"), "Published %d pages, %d failures");
        batchaction(lam, engine, ids, |ds, o| versioned::recursive_publishable::publish_recursive(ds, o, translator(engine)), &msg)
    }

    fn applicable_pages(&self, lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<i64> {
        applicable_pages_helper(lam, ids, Can::Publish, true, false)
    }
}
