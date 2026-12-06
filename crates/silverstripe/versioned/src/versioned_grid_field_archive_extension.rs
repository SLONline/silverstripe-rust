//! `SilverStripe\Versioned\VersionedGridFieldArchiveExtension`: the GridFieldConfig_RecordEditor /
//! GridFieldConfig_RelationEditor extension that adds the archive action to a config.
//!
//! No ModelAdmin of the ported site lists a versioned model, so the configs built in Rust call this where a
//! versioned list needs it (it isn't applied to every config: VersionedGridFieldRemoveComponentsExtension takes
//! the action out of a non-versioned list again before it renders).

use std::rc::Rc;

use framework::forms::grid_field::grid_field::GridFieldComponent;
use framework::forms::grid_field::grid_field_delete_action::CLASS as DELETE_ACTION;

use crate::grid_field_archive_action::GridFieldArchiveAction;

/// `VersionedGridFieldArchiveExtension`.
pub struct VersionedGridFieldArchiveExtension;

impl VersionedGridFieldArchiveExtension {
    /// updateConfig(): `addComponent(new GridFieldArchiveAction(), GridFieldDeleteAction::class)` (before the
    /// first delete action, else last)
    pub fn update_config(components: &mut Vec<Rc<dyn GridFieldComponent>>) {
        let action: Rc<dyn GridFieldComponent> = Rc::new(GridFieldArchiveAction);
        match components.iter().position(|c| c.class() == DELETE_ACTION) {
            Some(i) => components.insert(i, action),
            None => components.push(action),
        }
    }
}
