//! `SilverStripe\Core\Validation\FieldValidation\SymfonyFieldValidatorTrait` (trait) –
//! validateValue() of a SymfonyFieldValidatorInterface validator: the parent's validateValue(),
//! then (only when that passed) ConstraintValidator::validate() over getConstraint().

use super::field_validator::FieldValidator;
use super::symfony_field_validator_interface::SymfonyFieldValidatorInterface;
use crate::core::validation::constraint_validator::ConstraintValidator;
use crate::core::validation::validation_result::ValidationResult;
use crate::view::i18n::Translator;

/// validateValue() given the parent class's result
pub fn validate_value<V: FieldValidator + SymfonyFieldValidatorInterface + ?Sized>(v: &V, parent_result: ValidationResult, t: &Translator) -> ValidationResult {
    let mut result = parent_result;
    if !result.is_valid() {
        return result;
    }
    let constraint = v.get_constraint(t);
    match ConstraintValidator::validate(&v.base().value, &constraint, &v.base().name) {
        Ok(validation_result) => {
            result.combine_and(&validation_result);
            result
        }
        // an empty constraint list throws InvalidArgumentException; no validator returns one
        Err(_) => result,
    }
}
