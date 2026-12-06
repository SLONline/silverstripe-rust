//! `SilverStripe\Versioned\RecursivePublishableHandler`: the LeftAndMain extension that publishes a saved record
//! without Versioned (with its owned records) after a CMS save.
//!
//! The same hook stands for VersionedGridFieldItemRequest::saveFormIntoRecord(), which publishes a saved
//! non-versioned record of a GridField detail form the same way (registered as the ItemRequest's onAfterSave).

use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;
use framework::view::i18n::Translator;

/// `RecursivePublishableHandler` (Extension of LeftAndMain).
pub struct RecursivePublishableHandler;

impl RecursivePublishableHandler {
    /// onAfterSave($record): any versioned record has an explicit publish already
    pub fn on_after_save(ds: &DataStore, record: &mut DataObject, i18n: &Translator) -> Result<(), OrmError> {
        if crate::versioned::versioned_of(record.class()).is_none() {
            crate::recursive_publishable::publish_recursive(ds, record, i18n)?;
        }
        Ok(())
    }
}
