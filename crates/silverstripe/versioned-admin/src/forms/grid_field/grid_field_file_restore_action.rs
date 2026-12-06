//! `SilverStripe\VersionedAdmin\Forms\GridField\GridFieldFileRestoreAction` – GridFieldRestoreAction of the
//! archived Files list: the "Restore to draft" action only for a file whose content still exists in the
//! asset store (getRestoreAction()).

use std::rc::Rc;

use framework::forms::grid_field::grid_field::GridRecord;
use framework::view::value::Value;
use versioned::grid_field_restore_action::GridFieldRestoreAction;

/// The PHP class name of the component.
pub const CLASS: &str = "SilverStripe\\VersionedAdmin\\Forms\\GridField\\GridFieldFileRestoreAction";

/// The record field holding `$record instanceof File && $record->exists()`
pub const FILE_EXISTS_FIELD: &str = "FileExists";

/// `GridFieldFileRestoreAction`.
pub struct GridFieldFileRestoreAction;

impl GridFieldFileRestoreAction {
    /// `new GridFieldFileRestoreAction()`
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> GridFieldRestoreAction {
        GridFieldRestoreAction { class: CLASS, shows_for: Self::get_restore_action }
    }

    /// getRestoreAction(): only if the file exists (then parent::getRestoreAction())
    fn get_restore_action(record: &Rc<dyn GridRecord>) -> bool {
        matches!(record.field(FILE_EXISTS_FIELD), Value::Bool(true))
    }
}
