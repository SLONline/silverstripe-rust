//! `SilverStripe\AssetAdmin\BatchAction\DeleteAssets` – the `delete` batch action of the Files section
//! (`AssetAdmin::init()`: CMSBatchActionHandler::register('delete', DeleteAssets::class, Folder::class)):
//! deletes the folders the member can delete; every selected folder is reported as deleted.

use std::rc::Rc;

use admin::cms_batch_action::CMSBatchAction;
use admin::left_and_main::LeftAndMain;
use assets::File;
use framework::control::Response;
use framework::json::Json;
use framework::orm::data_object::DataObject;
use framework::orm::Stage;
use framework::view::Engine;

/// The PHP class name of DeleteAssets.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\BatchAction\\DeleteAssets";

/// `DeleteAssets`: the batch action that deletes the selected files and folders.
pub struct DeleteAssets;

/// The registered batch actions of AssetAdmin
pub static ACTIONS: &[admin::cms_batch_action_handler::RegisteredAction] = &[("delete", &DeleteAssets)];

/// CMSBatchActionHandler::getPages() for Folder: Versioned::get_including_deleted(Folder)->byIDs($ids)
/// (the draft record, else the live one; default sort Name)
fn get_pages(lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<File> {
    let ds = &lam.st.store;
    let mut out: Vec<File> = vec![];
    for id in ids {
        if out.iter().any(|f| f.id == *id) {
            continue;
        }
        let file = File::by_id_in(ds, Stage::Draft, *id).or_else(|| File::by_id_in(ds, Stage::Live, *id));
        if let Some(f) = file.filter(File::is_folder) {
            out.push(f);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

impl CMSBatchAction for DeleteAssets {
    fn get_action_title(&self, engine: &Engine) -> String {
        engine.translate(&format!("{CLASS}.TITLE"), "Delete folders")
    }

    /// CMSBatchAction::applicablePages(): all of them
    fn applicable_pages(&self, _lam: &Rc<LeftAndMain>, ids: &[i64]) -> Vec<i64> {
        ids.to_vec()
    }

    fn run(&self, lam: &Rc<LeftAndMain>, _engine: &Engine, ids: &[i64]) -> Response {
        let ds = &lam.st.store;
        let mut deleted = vec![];
        for record in get_pages(lam, ids) {
            if record.can_delete(ds) {
                if let Ok(Some(mut obj)) = DataObject::get_by_id(ds, assets::FOLDER_CLASS, record.id) {
                    let _ = obj.delete(ds);
                }
            }
            deleted.push((record.id.to_string(), Json::List(vec![])));
        }
        let deleted = if deleted.is_empty() { Json::List(vec![]) } else { Json::Map(deleted) };
        let body = Json::Map(vec![("modified".into(), Json::List(vec![])), ("deleted".into(), deleted)]).encode();
        Response { status: 200, headers: vec![("content-type", "application/json".into())], body }
    }
}
