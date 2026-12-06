//! `SilverStripe\Core\Validation\FieldValidation\OptionFieldValidator`.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// `OptionFieldValidator`: the value must be one of the options.
pub struct OptionFieldValidator {
    /// The shared validator state (name, value, allowNull).
    pub base: FieldValidatorBase,
    /// The allowed values (compared strictly).
    pub options: Vec<PhpValue>,
}

impl OptionFieldValidator {
    /// `__construct($name, $value, $options)`
    pub fn new(name: &str, value: PhpValue, options: Vec<PhpValue>) -> Self {
        OptionFieldValidator { base: FieldValidatorBase::new(name, value), options }
    }
}

impl FieldValidator for OptionFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    /// OptionFieldValidator::validateValue() / checkValueInOptions() (strict in_array)
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        if !self.base.value.in_array(&self.options, true) {
            let m = t.t("SilverStripe\\Core\\Validation\\FieldValidation\\OptionFieldValidator.NOTALLOWED", "Not an allowed value", &[]);
            result.add_field_error_cast(&self.base.name, &m, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
}
