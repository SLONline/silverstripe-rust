//! `SilverStripe\Admin\Forms\GridFieldDetailFormUnsavedChangesIndicatorExtension` – adds the
//! UnsavedChangesIndicator to the actions of GridFieldDetailForm_ItemRequest.

use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;

use super::unsaved_changes_indicator::UnsavedChangesIndicator;

/// updateFormActions()
pub fn update_form_actions(actions: &FieldList) {
    let indicator = rc(UnsavedChangesIndicator::new());
    // Find a candidate to insertAfter()
    for candidate in ["action_doDelete", "MajorActions"] {
        if actions.field_by_name(candidate).is_some() {
            actions.insert_after(candidate, indicator, false);
            return;
        }
    }
    // Fallback to appending
    actions.push(indicator);
}
