//! `SilverStripe\Admin\CMSBatchAction` – an action applied to several records of the tree at once.
//! The ORM work of an action (batchaction(), applicablePagesHelper()) lives with the record class
//! (the cms crate's batch actions); this module holds the interface and the JSON response.

use std::rc::Rc;

use framework::control::Response;
use framework::json::Json;
use framework::view::Engine;

use crate::left_and_main::LeftAndMain;

/// `SilverStripe\Admin\CMSBatchAction`: an action applied to the records selected in the CMS tree.
pub trait CMSBatchAction: Sync {
    /// getActionTitle()
    fn get_action_title(&self, engine: &Engine) -> String;
    /// applicablePages($ids)
    fn applicable_pages(&self, lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<i64>;
    /// run($objs): `ids` are the records CMSBatchActionHandler::getPages() selects
    fn run(&self, lam: &Rc<LeftAndMain>, engine: &Engine, ids: &[i64]) -> Response;
    /// canView()
    fn can_view(&self) -> bool {
        true
    }
}

/// the `$status` of batchaction(): id-keyed maps in insertion order
#[derive(Default)]
pub struct BatchStatus {
    /// Modified records: ID and the new tree title.
    pub modified: Vec<(i64, String)>,
    /// IDs of records that failed.
    pub error: Vec<i64>,
    /// IDs of deleted records.
    pub deleted: Vec<i64>,
    /// IDs of records that succeeded.
    pub success: Vec<i64>,
}

impl BatchStatus {
    fn ids(list: &[i64]) -> Json {
        if list.is_empty() {
            return Json::List(vec![]);
        }
        Json::Map(list.iter().map(|i| (i.to_string(), Json::Int(*i))).collect())
    }

    /// json_encode($status)
    pub fn encode(&self) -> String {
        let modified = if self.modified.is_empty() {
            Json::List(vec![])
        } else {
            Json::Map(
                self.modified.iter().map(|(i, t)| (i.to_string(), Json::Map(vec![("TreeTitle".into(), Json::Str(t.clone()))]))).collect(),
            )
        };
        Json::Map(vec![
            ("modified".into(), modified),
            ("error".into(), Self::ids(&self.error)),
            ("deleted".into(), Self::ids(&self.deleted)),
            ("success".into(), Self::ids(&self.success)),
        ])
        .encode()
    }
}

/// response($successMessage, $status): 200 with the status as JSON. PHP sets the message (sprintf of
/// the success and error counts) as the reason phrase, which PHP-FPM behind nginx does not pass on
/// (the status line stays `200 OK`), so it is not sent.
pub fn response(_success_message: &str, status: &BatchStatus) -> Response {
    Response { status: 200, headers: vec![("content-type", "application/json".into())], body: status.encode() }
}
