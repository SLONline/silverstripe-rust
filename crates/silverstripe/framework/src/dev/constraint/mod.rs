//! `SilverStripe\Dev\Constraint` – the PHPUnit constraints of SapphireTest's list assertions

pub mod model_data_contains;
pub mod ss_list_contains;
pub mod ss_list_contains_only;
pub mod ss_list_contains_only_matching_items;

use crate::orm::data_object::DataObject;
use crate::php_serialize::PhpValue;

/// `$other->$fieldName` of an item of the list
pub trait FieldAccess {
    /// `$item->$name`: the value of a field of the item
    fn field_value(&self, name: &str) -> PhpValue;
}

impl FieldAccess for DataObject {
    fn field_value(&self, name: &str) -> PhpValue {
        self.get_field(name)
    }
}

/// an ArrayData-like record
impl FieldAccess for [(String, PhpValue)] {
    fn field_value(&self, name: &str) -> PhpValue {
        self.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null)
    }
}

impl FieldAccess for Vec<(String, PhpValue)> {
    fn field_value(&self, name: &str) -> PhpValue {
        self.as_slice().field_value(name)
    }
}

/// A match: field name => value, in order
pub type Match = Vec<(String, PhpValue)>;

/// Constraint::fail(): `Failed asserting that {other} {toString()}.` (the export of `$other` is given by
/// the caller), the description first
pub fn failure_message(other: &str, to_string: &str, description: &str) -> String {
    let message = format!("Failed asserting that {other} {to_string}.");
    if description.is_empty() {
        message
    } else {
        format!("{description}\n{message}")
    }
}

/// `'"' . key($match) . '" is "' . current($match) . '"'`
pub fn first_match_to_string(m: &Match) -> String {
    let (k, v) = m.first().map(|(k, v)| (k.clone(), v.to_php_string())).unwrap_or_default();
    format!("contains only Objects where \"{k}\" is \"{v}\"")
}
