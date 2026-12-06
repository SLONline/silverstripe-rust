//! `SilverStripe\CMS\BatchActions\CMSBatchAction_Archive` – delete items from both stage and live (archive).

use std::rc::Rc;

use admin::cms_batch_action::CMSBatchAction;
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::view::Engine;

use super::{applicable_pages_helper, batchaction, Can};

const CLASS: &str = "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Archive";

/// `SilverStripe\CMS\BatchActions\CMSBatchAction_Archive`
pub struct CMSBatchActionArchive;

impl CMSBatchAction for CMSBatchActionArchive {
    fn get_action_title(&self, engine: &Engine) -> String {
        engine.translate(&format!("{CLASS}.TITLE"), "Unpublish and archive")
    }

    fn run(&self, lam: &Rc<LeftAndMain>, engine: &Engine, ids: &[i64]) -> Response {
        let msg = engine.translate(&format!("{CLASS}.RESULT"), "Deleted %d pages from draft and live, and sent them to the archive");
        batchaction(lam, engine, ids, versioned::versioned::do_archive, &msg)
    }

    fn applicable_pages(&self, lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<i64> {
        applicable_pages_helper(lam, ids, Can::Delete, true, true)
    }
}
