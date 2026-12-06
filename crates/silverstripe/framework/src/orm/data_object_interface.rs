//! `SilverStripe\ORM\DataObjectInterface` – what a form saves into (Form::saveInto(), FormField::saveInto()):
//! write(), delete(), `__get()` and setCastedField(). DataObject implements it.

use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// What a form can save into: write, delete, read a property and set a casted field.
pub trait DataObjectInterface {
    /// write(): the record's ID
    fn write(&mut self, ds: &DataStore) -> Result<i64, OrmError>;
    /// delete()
    fn delete(&mut self, ds: &DataStore) -> Result<(), OrmError>;
    /// __get($property)
    fn get(&self, ds: &DataStore, property: &str) -> Result<PhpValue, OrmError>;
    /// setCastedField($fieldName, $val)
    fn set_casted_field(&mut self, ds: &DataStore, field_name: &str, val: PhpValue);
}

impl DataObjectInterface for DataObject {
    fn write(&mut self, ds: &DataStore) -> Result<i64, OrmError> {
        DataObject::write(self, ds)
    }
    fn delete(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        DataObject::delete(self, ds)
    }
    fn get(&self, ds: &DataStore, property: &str) -> Result<PhpValue, OrmError> {
        self.get_field_in(ds, property)
    }
    fn set_casted_field(&mut self, ds: &DataStore, field_name: &str, val: PhpValue) {
        DataObject::set_casted_field(self, ds, field_name, val)
    }
}
