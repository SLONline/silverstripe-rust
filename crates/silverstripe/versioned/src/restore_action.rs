//! `SilverStripe\Versioned\RestoreAction`: restores an archived record to draft and reports the result.
//!
//! The methods of the restored class that live in other modules (canRestoreToDraft(), doRestoreToStage(),
//! i18n_singular_name(), CMSEditLink()) come from the caller as a `RestoreItem`.

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::{DataStore, Stage};
use framework::view::dbfield::raw2xml;
use framework::view::i18n::Translator;

use crate::versioned as v;

const CLASS: &str = "SilverStripe\\Versioned\\RestoreAction";
const HIERARCHY: &str = "SilverStripe\\ORM\\Hierarchy\\Hierarchy";

/// The methods of the item's class RestoreAction calls
pub trait RestoreItem {
    /// canRestoreToDraft()
    fn can_restore_to_draft(&self, item: &DataObject) -> bool;
    /// `$archivedItem->doRestoreToStage()` of a class that has it (SiteTree); otherwise
    /// `writeToStage(DRAFT)` and the draft record
    fn do_restore_to_stage(&self, ds: &DataStore, archived: &mut DataObject) -> Result<Option<DataObject>, OrmError> {
        v::write_to_stage(ds, archived, Stage::Draft)?;
        v::get_by_stage(archived.class(), Stage::Draft).by_id(ds, archived.id())
    }
    /// i18n_singular_name() of a class
    fn i18n_singular_name(&self, class: &str) -> String;
    /// CMSEditLink() of a record (None: the class has none, or it is empty)
    fn cms_edit_link(&self, record: &DataObject) -> Option<String>;
}

/// The ValidationException restore() throws: HTTP code and message
#[derive(Clone, Debug, PartialEq)]
pub struct RestoreError {
    /// The HTTP status code.
    pub code: u16,
    /// The message.
    pub message: String,
}

/// The message restore() returns: `['text' => …, 'type' => …]` (the text is HTML)
#[derive(Clone, Debug, PartialEq)]
pub struct RestoreMessage {
    /// The message text (HTML).
    pub text: String,
    /// The message type (`good`, `notice` or `warning`).
    pub ty: &'static str,
}

/// `SilverStripe\Versioned\RestoreAction`.
pub struct RestoreAction;

impl RestoreAction {
    /// RestoreAction::restore($item): restore an archived item to draft (to the top level when its parent is
    /// gone)
    pub fn restore(ds: &DataStore, i18n: &Translator, item: &DataObject, methods: &dyn RestoreItem) -> Result<RestoreMessage, RestoreError> {
        let db = |e: OrmError| RestoreError { code: 500, message: e.message };
        let is_archived = v::is_archived(ds, item).map_err(db)?;
        if !methods.can_restore_to_draft(item) {
            return Err(RestoreError {
                code: 403,
                message: i18n.t(&format!("{CLASS}.RESTORE_FALIURE_PERMISSION"), "Insufficient permission to restore item", &[]),
            });
        }
        if !is_archived {
            return Err(RestoreError {
                code: 409,
                message: i18n.t(&format!("{CLASS}.RESTORE_FALIURE_STATE"), "This item already exists and cannot be restored", &[]),
            });
        }
        let record_failure = || RestoreError { code: 400, message: i18n.t(&format!("{CLASS}.RESTORE_FALIURE_RECORD"), "Unable to restore item", &[]) };
        if item.class().is_empty() || item.id() == 0 {
            return Err(record_failure());
        }
        let changed_location = Self::should_restore_to_root(ds, item).map_err(db)?;
        let Some(mut archived) = v::get_latest_version(ds, item.class(), item.id()).map_err(db)? else {
            return Err(record_failure());
        };
        let restored = methods.do_restore_to_stage(ds, &mut archived).map_err(db)?.unwrap_or(archived);
        Ok(Self::get_restore_message(i18n, item, &restored, changed_location, methods))
    }

    /// RestoreAction::getRestoreMessage(): the message after a restore (escaped, rendered as HTML)
    pub fn get_restore_message(
        i18n: &Translator,
        original: &DataObject,
        restored: &DataObject,
        changed_location: bool,
        methods: &dyn RestoreItem,
    ) -> RestoreMessage {
        let title = restored.get_str("Title");
        let mut restored_id = raw2xml(&if title.is_empty() { restored.id().to_string() } else { title.clone() });
        let restored_type = raw2xml(&methods.i18n_singular_name(restored.class()).to_lowercase());
        if let Some(link) = methods.cms_edit_link(restored).filter(|l| !l.is_empty()) {
            restored_id = format!("<a href=\"{}\">{restored_id}</a>", raw2xml(&link));
        }
        let changed = if original.get_field("URLSegment") != restored.get_field("URLSegment") {
            Some(("URL", raw2xml(&format!("../{}", restored.get_str("URLSegment")))))
        } else if original.get_field("Title") != restored.get_field("Title") {
            Some(("Name", raw2xml(&title)))
        } else {
            None
        };
        if changed_location {
            RestoreMessage {
                text: i18n.t(
                    &format!("{CLASS}.RESTORE_CHANGEDLOCATION"),
                    "Restored the {model} \"{id}\" to the top level as original location cannot be found.",
                    &[("model", restored_type), ("id", restored_id)],
                ),
                ty: "notice",
            }
        } else if let Some((property, value)) = changed {
            RestoreMessage {
                text: i18n.t(
                    &format!("{CLASS}.RESTORE_CHANGEDPROPERTY"),
                    "A {model} already exists with the same {property}. \"{id}\" has been restored with a new {property} ({value}).",
                    &[("model", restored_type), ("property", property.to_string()), ("id", restored_id), ("value", value)],
                ),
                ty: "warning",
            }
        } else {
            RestoreMessage {
                text: i18n.t(
                    &format!("{CLASS}.RESTORE_SUCCESS"),
                    "Successfully restored the {model} \"{id}\"",
                    &[("model", restored_type), ("id", restored_id)],
                ),
                ty: "good",
            }
        }
    }

    /// RestoreAction::shouldRestoreToRoot(): a Hierarchy record whose parent no longer exists (in the current
    /// stage)
    pub fn should_restore_to_root(ds: &DataStore, record: &DataObject) -> Result<bool, OrmError> {
        let parent_id = record.get_field("ParentID");
        if DataObjectSchema::has_extension(record.class(), HIERARCHY) && parent_id.truthy() {
            // Hierarchy::getParent(): the parent record of the base class
            let parent = DataList::create(&record.base_class()).in_stage(ds.get_stage()).by_id(ds, parent_id.to_int())?;
            return Ok(parent.is_none());
        }
        Ok(false)
    }
}
