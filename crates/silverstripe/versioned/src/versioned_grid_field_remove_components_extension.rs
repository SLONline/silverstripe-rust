//! `SilverStripe\Versioned\VersionedGridFieldRemoveComponentsExtension`: the GridField extension that takes the
//! versioned components out of a GridField whose model isn't versioned.

use framework::forms::grid_field::grid_field::GridField;

use crate::grid_field_archive_action::CLASS as ARCHIVE_ACTION;
use crate::grid_field_restore_action::CLASS as RESTORE_ACTION;

/// `VersionedGridFieldRemoveComponentsExtension` (Extension of GridField).
pub struct VersionedGridFieldRemoveComponentsExtension;

impl VersionedGridFieldRemoveComponentsExtension {
    /// onBeforeRenderHolder()
    pub fn on_before_render_holder(gf: &GridField) {
        // an empty model class (getModelClass() throws a LogicException): nothing to do
        if gf.model.class.is_empty() {
            return;
        }
        if crate::versioned::versioned_of(&gf.model.class).is_none() {
            gf.remove_components(ARCHIVE_ACTION);
            gf.remove_components(RESTORE_ACTION);
        }
    }
}
