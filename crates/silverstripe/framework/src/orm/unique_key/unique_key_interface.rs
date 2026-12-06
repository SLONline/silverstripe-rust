//! SilverStripe\ORM\UniqueKey\UniqueKeyInterface: a key that tells model objects apart (cache keys)

use crate::orm::data_object::DataObject;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\UniqueKey\UniqueKeyInterface`: generates unique keys for model objects.
pub trait UniqueKeyInterface {
    /// generateKey(DataObject $object, array $keyComponents = [])
    fn generate_key(&self, object: &DataObject, key_components: &PhpValue) -> String;
}
