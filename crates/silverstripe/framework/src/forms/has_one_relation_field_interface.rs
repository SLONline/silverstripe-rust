//! `SilverStripe\Forms\HasOneRelationFieldInterface` – the marker of a field that edits a has_one relation
//! (RequiredFieldsValidator treats its '0' value as empty). PHP's implementors: TreeDropdownField and
//! SearchableDropdownField (and their subclasses).

use super::form_field::FormFieldTrait;

/// PHP class name `SilverStripe\Forms\HasOneRelationFieldInterface`.
pub const HAS_ONE_RELATION_FIELD_INTERFACE: &str = "SilverStripe\\Forms\\HasOneRelationFieldInterface";

/// The classes that implement the interface
pub const IMPLEMENTORS: &[&str] = &["SilverStripe\\Forms\\TreeDropdownField", "SilverStripe\\Forms\\SearchableDropdownField"];

/// `is_a($field, HasOneRelationFieldInterface::class)`
pub fn is_has_one_relation_field(field: &dyn FormFieldTrait) -> bool {
    IMPLEMENTORS.iter().any(|c| field.is_a(c))
}
