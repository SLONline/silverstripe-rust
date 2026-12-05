//! `SilverStripe\Core\Validation\FieldValidation\FieldValidationInterface` (interface) – a field
//! whose value is validated by its `field_validators` (FormField, DBField): its name, its value and
//! the value to validate.

use crate::core::validation::validation_interface::ValidationInterface;
use crate::php_serialize::PhpValue;

pub trait FieldValidationInterface: ValidationInterface {
    /// getName()
    fn get_name(&self) -> String;
    /// getValue()
    fn get_value(&self) -> PhpValue;
    /// getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue;
}
