//! `SilverStripe\Versioned\RecursiveStagesInterface`: "smart" dirty state of a model and its owned models

use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;

/// `RecursiveStagesInterface`.
pub trait RecursiveStagesInterface {
    /// stagesDifferRecursive(): the draft and live stages of the object or of an object it owns differ
    fn stages_differ_recursive(&self, ds: &DataStore, object: &DataObject) -> Result<bool, OrmError>;
}
