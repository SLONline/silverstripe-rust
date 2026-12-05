//! `SilverStripe\Core\Validation\FieldValidation\FieldValidator` – abstract validator of one value.

use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// FieldValidator properties
pub struct FieldValidatorBase {
    pub name: String,
    pub value: PhpValue,
    pub allow_null: bool,
}

impl FieldValidatorBase {
    pub fn new(name: &str, value: PhpValue) -> Self {
        FieldValidatorBase { name: name.into(), value, allow_null: true }
    }
}

pub trait FieldValidator {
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
