//! `SilverStripe\Versioned\VersionedGridFieldDetailForm`: the GridFieldDetailForm extension that handles the
//! items of a versioned or publishable record with VersionedGridFieldItemRequest.

use framework::orm::data_object::DataObject;

/// DataObject.versioned_gridfield_extensions
pub const VERSIONED_GRIDFIELD_EXTENSIONS: bool = true;

/// `VersionedGridFieldDetailForm` (Extension of GridFieldDetailForm).
pub struct VersionedGridFieldDetailForm;

impl VersionedGridFieldDetailForm {
    /// updateItemRequestClass(): whether the item request of `record` is a VersionedGridFieldItemRequest
    /// (`assigned`: a class set with setItemRequestClass(), which is kept; `current_is_versioned`: the class
    /// chosen so far is already a VersionedGridFieldItemRequest subclass)
    pub fn update_item_request_class(record: Option<&DataObject>, assigned: bool, current_is_versioned: bool) -> bool {
        // Avoid overriding explicitly assigned class name if set using setItemRequestClass()
        if assigned {
            return current_is_versioned;
        }
        // every DataObject is RecursivePublishable
        let Some(_record) = record else { return current_is_versioned };
        VERSIONED_GRIDFIELD_EXTENSIONS || current_is_versioned
    }
}
