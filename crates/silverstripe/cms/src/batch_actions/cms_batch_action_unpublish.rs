//! `SilverStripe\CMS\BatchActions\CMSBatchAction_Unpublish` – unpublish items in batch.

use std::rc::Rc;

use admin::cms_batch_action::CMSBatchAction;
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::view::Engine;

use super::{applicable_pages_helper, batchaction, Can};

const CLASS: &str = "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Unpublish";

/// `SilverStripe\CMS\BatchActions\CMSBatchAction_Unpublish`
pub struct CMSBatchActionUnpublish;

impl CMSBatchAction for CMSBatchActionUnpublish {
    fn get_action_title(&self, engine: &Engine) -> String {
        engine.translate(&format!("{CLASS}.UNPUBLISH_PAGES"), "Unpublish")
    }

    fn run(&self, lam: &Rc<LeftAndMain>, engine: &Engine, ids: &[i64]) -> Response {
        let msg = engine.translate(&format!("{CLASS}.UNPUBLISHED_PAGES"), "Unpublished %d pages");
        batchaction(lam, engine, ids, versioned::versioned::do_unpublish, &msg)
    }

    fn applicable_pages(&self, lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<i64> {
        applicable_pages_helper(lam, ids, Can::Unpublish, false, true)
    }
}
