//! `SilverStripe\Core\Validation\FieldValidation\FieldValidator` – abstract validator of one value.

use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// FieldValidator properties
pub struct FieldValidatorBase {
    /// The field name, used for the field errors.
    pub name: String,
    /// The value to validate.
    pub value: PhpValue,
    /// Whether null is a valid value (default true).
    pub allow_null: bool,
}

impl FieldValidatorBase {
    /// `__construct($name, $value)`: null allowed.
    pub fn new(name: &str, value: PhpValue) -> Self {
        FieldValidatorBase { name: name.into(), value, allow_null: true }
    }
}

/// `SilverStripe\Core\Validation\FieldValidation\FieldValidator`: validates one value.
pub trait FieldValidator {
    /// The shared validator state (name, value, allowNull).
    fn base(&self) -> &FieldValidatorBase;

    /// FieldValidator::validate()
    fn validate(&self, t: &Translator) -> ValidationResult {
        let b = self.base();
        if b.value.is_null() && b.allow_null {
            return ValidationResult::new();
        }
        self.validate_value(t)
    }

    /// FieldValidator::validateValue()
    fn validate_value(&self, t: &Translator) -> ValidationResult;
}
