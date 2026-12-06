//! `SilverStripe\Dev\BehatFixtureFactory` – a FixtureFactory that copies the identifier of an object into
//! its Name or Title (the first of the two the class has) unless the data sets it; files name themselves

use std::ops::{Deref, DerefMut};

use super::fixture_factory::FixtureFactory;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\BehatFixtureFactory";

#[derive(Default)]
/// `BehatFixtureFactory`: a FixtureFactory (reached through `Deref`) that names created objects after their identifier
pub struct BehatFixtureFactory {
    /// the wrapped FixtureFactory (the PHP parent class)
    pub factory: FixtureFactory,
}

impl Deref for BehatFixtureFactory {
    type Target = FixtureFactory;
    fn deref(&self) -> &FixtureFactory {
        &self.factory
    }
}

impl DerefMut for BehatFixtureFactory {
    fn deref_mut(&mut self) -> &mut FixtureFactory {
        &mut self.factory
    }
}

/// singleton($name)->hasField($fieldName): a database field, or a `get{$field}()` getter
/// (DataObject::getTitle() gives every record a Title; Member::getName() is the only Name getter)
fn has_field(class: &str, field: &str) -> bool {
    DataObjectSchema::field_spec(class, field).is_some()
        || field == "Title"
        || (field == "Name" && DataObjectSchema::ancestry(class).iter().any(|c| c.eq_ignore_ascii_case(crate::security::member::CLASS)))
}

impl BehatFixtureFactory {
    /// An empty factory
    pub fn new() -> BehatFixtureFactory {
        BehatFixtureFactory::default()
    }

    /// createObject($name, $identifier, $data)
    pub fn create_object(&mut self, ds: &DataStore, name: &str, identifier: &str, data: Option<PhpValue>) -> Result<DataObject, OrmError> {
        let mut data = match data {
            Some(PhpValue::Array(a)) => a,
            _ => vec![],
        };
        // Copy identifier to some visible property unless its already defined.
        // Exclude files, since they generate their own named based on the file path.
        let is_file = DataObjectSchema::ancestry(name).iter().any(|c| c.eq_ignore_ascii_case("SilverStripe\\Assets\\File"));
        if !is_file {
            for field_name in ["Name", "Title"] {
                // singleton($name)->hasField($fieldName) && !isset($data[$fieldName]) (missing or null)
                let pos = data.iter().position(|(k, _)| matches!(k, Key::Str(s) if s == field_name));
                if has_field(name, field_name) && pos.is_none_or(|i| data[i].1.is_null()) {
                    match pos {
                        Some(i) => data[i].1 = PhpValue::str(identifier),
                        None => data.push((Key::Str(field_name.to_string()), PhpValue::str(identifier))),
                    }
                    break;
                }
            }
        }
        self.factory.create_object(ds, name, identifier, Some(PhpValue::Array(data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_or_name() {
        assert!(has_field("SilverStripe\\Security\\Group", "Title"));
        assert!(!has_field("SilverStripe\\Security\\Group", "Name"));
        assert!(has_field("SilverStripe\\Security\\Member", "Name"));
    }
}
