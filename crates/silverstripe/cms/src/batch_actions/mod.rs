//! `SilverStripe\CMS\BatchActions` (cms/code/BatchActions) – the batch actions of the page tree, with the ORM side of
//! SilverStripe\Admin\CMSBatchAction (batchaction(), applicablePagesHelper()) and
//! CMSBatchActionHandler::getPages() for SiteTree.
//!
//! Difference from PHP: the permission of a record that exists only on live is checked on its
//! draft tree record when there is one, else only ADMIN / SITETREE_EDIT_ALL grant it.

pub mod cms_batch_action_archive;
pub mod cms_batch_action_publish;
pub mod cms_batch_action_unpublish;

use std::rc::Rc;

use admin::cms_batch_action::{response, BatchStatus};
use admin::cms_batch_action_handler::RegisteredAction;
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::{DataStore, Stage};
use framework::security::Member;
use framework::view::Engine;

use crate::controllers::cms_main::SITE_TREE;
use crate::controllers::cms_main_tree;

/// CMSBatchActionHandler::register() calls of cms/_config/batchactions.yml (in batchActionList() order)
pub static ACTIONS: &[RegisteredAction] = &[
    ("archive", &cms_batch_action_archive::CMSBatchActionArchive),
    ("unpublish", &cms_batch_action_unpublish::CMSBatchActionUnpublish),
    ("publish", &cms_batch_action_publish::CMSBatchActionPublish),
];

/// a permission method of SiteTree / Versioned checked by applicablePagesHelper()
#[derive(Clone, Copy)]
pub enum Can {
    /// canPublish()
    Publish,
    /// canUnpublish()
    Unpublish,
    /// canDelete()
    Delete,
}

/// SiteTree::canEdit() of a record id (its draft tree record)
fn can_edit(store: &DataStore, member: &Member, id: i64) -> bool {
    match cms_main_tree::page(store, id) {
        Some(p) => cms_main_tree::can_edit(store, Some(member), &p),
        None => member.has_permission(&["SITETREE_EDIT_ALL"]),
    }
}

/// InheritedPermissions::canDeleteMultiple() for one record: it and its draft children can be deleted
fn can_delete_inherited(store: &DataStore, member: &Member, id: i64) -> bool {
    if !can_edit(store, member, id) {
        return false;
    }
    cms_main_tree::children(store, id).iter().filter(|c| c.id != id).all(|c| can_delete_inherited(store, member, c.id))
}

/// `$obj->$methodName()` of applicablePagesHelper()
pub fn can(store: &DataStore, member: Option<&Member>, id: i64, what: Can) -> bool {
    let Some(m) = member else { return false };
    match what {
        // Versioned::canPublish(): ADMIN, else canEdit()
        Can::Publish => m.has_permission(&["ADMIN"]) || can_edit(store, m, id),
        // Versioned::canUnpublish(): ADMIN, else canPublish()
        Can::Unpublish => m.has_permission(&["ADMIN"]) || can_edit(store, m, id),
        // SiteTree::canDelete()
        Can::Delete => m.has_permission(&["ADMIN", "SITETREE_EDIT_ALL"]) || can_delete_inherited(store, m, id),
    }
}

/// the IDs of `ids` that exist in a stage, in the default sort (`Sort`)
fn ids_in_stage(store: &DataStore, ids: &[i64], stage: Stage) -> Vec<i64> {
    if ids.is_empty() {
        return vec![];
    }
    framework::orm::data_list::DataList::create(SITE_TREE)
        .in_stage(stage)
        .by_ids(ids)
        .sort("Sort", "ASC")
        .to_vec(store)
        .map(|l| l.into_iter().map(|o| o.id()).collect())
        .unwrap_or_default()
}

/// CMSBatchAction::applicablePagesHelper($ids, $methodName, $checkStagePages, $checkLivePages)
pub fn applicable_pages_helper(lam: &Rc<LeftAndMain>, ids: &[i64], what: Can, check_stage: bool, check_live: bool) -> Vec<i64> {
    let store = &lam.st.store;
    let member = lam.st.member.as_deref();
    let mut applicable = vec![];
    // Filter out the live-only ids
    let mut only_on_live: Vec<i64> = vec![];
    for id in ids {
        if !only_on_live.contains(id) {
            only_on_live.push(*id);
        }
    }
    if check_stage {
        for id in ids_in_stage(store, ids, Stage::Draft) {
            only_on_live.retain(|i| *i != id);
            if can(store, member, id, what) {
                applicable.push(id);
            }
        }
    }
    if check_live && !only_on_live.is_empty() {
        // the pages that only exist on live (deleted from stage)
        for id in ids_in_stage(store, &only_on_live, Stage::Live) {
            if can(store, member, id, what) {
                applicable.push(id);
            }
        }
    }
    applicable
}

/// CMSBatchAction::batchaction($objs, $helperMethod, $successMessage) over getPages($ids)
pub fn batchaction(
    lam: &Rc<LeftAndMain>,
    engine: &Engine,
    ids: &[i64],
    helper: impl Fn(&DataStore, &mut DataObject) -> Result<bool, OrmError>,
    success_message: &str,
) -> Response {
    let store = &lam.st.store;
    let member = lam.st.member.as_deref();
    let mut status = BatchStatus::default();
    // CMSBatchActionHandler::getPages(): get_including_deleted()->byIDs()
    let pages = versioned::versioned::get_including_deleted_by_ids(store, SITE_TREE, ids, Some("Sort")).unwrap_or_default();
    for mut obj in pages {
        // Perform the action
        let id = obj.id();
        if helper(store, &mut obj).unwrap_or(false) {
            status.success.push(id);
        } else {
            status.error.push(id);
        }
        // Now make sure the tree title is appropriately updated
        cms_main_tree::flush_cache(store);
        match cms_main_tree::page(store, id) {
            Some(p) => status.modified.push((id, cms_main_tree::record_tree_markup(store, member, &p, engine))),
            None => status.deleted.push(id),
        }
    }
    response(success_message, &status)
}

/// i18n of the current request for the actions (ChangeSet names)
pub fn translator(engine: &Engine) -> &framework::view::i18n::Translator {
    &engine.i18n
}


/// SiteTree::canEdit() / canDelete() / canPublish() / canUnpublish() for ChangeSetItem
pub struct SiteTreePermissions;

impl versioned::permissions::ObjectPermissions for SiteTreePermissions {
    fn can_edit(&self, ds: &DataStore, obj: &DataObject) -> bool {
        ds.viewer.as_deref().is_some_and(|m| can_edit(ds, m, obj.id()))
    }
    fn can_delete(&self, ds: &DataStore, obj: &DataObject) -> bool {
        can(ds, ds.viewer.as_deref(), obj.id(), Can::Delete)
    }
    fn can_publish(&self, ds: &DataStore, obj: &DataObject) -> bool {
        can(ds, ds.viewer.as_deref(), obj.id(), Can::Publish)
    }
    fn can_unpublish(&self, ds: &DataStore, obj: &DataObject) -> bool {
        can(ds, ds.viewer.as_deref(), obj.id(), Can::Unpublish)
    }
}
