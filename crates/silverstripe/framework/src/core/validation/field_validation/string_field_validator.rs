//! `SilverStripe\Core\Validation\FieldValidation\StringFieldValidator`.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

const CLASS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\StringFieldValidator";

/// `StringFieldValidator`: a string, optionally within min/max length (in characters).
pub struct StringFieldValidator {
    /// The shared validator state (name, value, allowNull).
    pub base: FieldValidatorBase,
    /// The minimum length, if any.
    pub min_length: Option<i64>,
    /// The maximum length, if any.
    pub max_length: Option<i64>,
}

impl StringFieldValidator {
    /// `__construct($name, $value, $minLength, $maxLength)`
    pub fn new(name: &str, value: PhpValue, min_length: Option<i64>, max_length: Option<i64>) -> Self {
        StringFieldValidator { base: FieldValidatorBase::new(name, value), min_length, max_length }
    }
}

/// StringFieldValidator::validateValue()
pub fn validate_value(v: &StringFieldValidator, t: &Translator) -> ValidationResult {
    let mut result = ValidationResult::new();
    let name = &v.base.name;
    let PhpValue::Str(s) = &v.base.value else {
        result.add_field_error_cast(name, &t.t(&format!("{CLASS}.WRONGTYPE"), "Must be a string", &[]), TYPE_ERROR, CAST_TEXT);
        return result;
    };
    let len = s.chars().count() as i64;
    if let Some(min) = v.min_length.filter(|m| len < *m) {
        let m = t.t(&format!("{CLASS}.TOOSHORT"), "Must have at least {minLength} characters", &[("minLength", min.to_string())]);
        result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
    }
    if let Some(max) = v.max_length.filter(|m| len > *m) {
        let m = t.t(&format!("{CLASS}.TOOLONG"), "Cannot have more than {maxLength} characters", &[("maxLength", max.to_string())]);
        result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
    }
    result
}

impl FieldValidator for StringFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        validate_value(self, t)
    }
}
