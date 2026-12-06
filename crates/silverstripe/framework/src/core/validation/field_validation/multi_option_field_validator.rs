//! `SilverStripe\Core\Validation\FieldValidation\MultiOptionFieldValidator` – every value of an array must be an option.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// `MultiOptionFieldValidator`: every value of an array must be one of the options.
pub struct MultiOptionFieldValidator {
    /// The shared validator state (name, value, allowNull).
    pub base: FieldValidatorBase,
    /// The allowed values (compared strictly).
    pub options: Vec<PhpValue>,
}

impl MultiOptionFieldValidator {
    /// `__construct($name, $value, $options)`
    pub fn new(name: &str, value: PhpValue, options: Vec<PhpValue>) -> Self {
        MultiOptionFieldValidator { base: FieldValidatorBase::new(name, value), options }
    }

    fn error(&self, result: &mut ValidationResult, t: &Translator) {
        let m = t.t("SilverStripe\\Core\\Validation\\FieldValidation\\OptionFieldValidator.NOTALLOWED", "Not an allowed value", &[]);
        result.add_field_error_cast(&self.base.name, &m, TYPE_ERROR, CAST_TEXT);
    }
}

impl FieldValidator for MultiOptionFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    /// MultiOptionFieldValidator::validateValue() (checkValueInOptions() for each value, strict in_array)
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        if !self.base.value.is_array() && !self.base.value.is_null() {
            self.error(&mut result, t);
            return result;
        }
        for v in self.base.value.values() {
            if !v.in_array(&self.options, true) {
                self.error(&mut result, t);
            }
        }
        result
    }
}
