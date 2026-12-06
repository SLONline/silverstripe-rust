//! `SilverStripe\Core\Validation\FieldValidation\NumericFieldValidator`.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

const CLASS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\NumericFieldValidator";

/// `NumericFieldValidator`: a numeric value, optionally within min/max.
pub struct NumericFieldValidator {
    /// The shared validator state (name, value, allowNull).
    pub base: FieldValidatorBase,
    /// The minimum value, if any.
    pub min_value: Option<i64>,
    /// The maximum value, if any.
    pub max_value: Option<i64>,
}

impl NumericFieldValidator {
    /// `__construct($name, $value, $minValue, $maxValue)`
    pub fn new(name: &str, value: PhpValue, min_value: Option<i64>, max_value: Option<i64>) -> Self {
        NumericFieldValidator { base: FieldValidatorBase::new(name, value), min_value, max_value }
    }
}

impl FieldValidator for NumericFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    /// NumericFieldValidator::validateValue()
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        let name = &self.base.name;
        let n = self.base.value.as_number();
        if !self.base.value.is_numeric() {
            result.add_field_error_cast(name, &t.t(&format!("{CLASS}.NOTNUMERIC"), "Must be numeric", &[]), TYPE_ERROR, CAST_TEXT);
        } else if let Some(min) = self.min_value.filter(|m| n.unwrap() < *m as f64) {
            let m = t.t(&format!("{CLASS}.TOOSMALL"), "Value cannot be less than {minValue}", &[("minValue", min.to_string())]);
            result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
        } else if let Some(max) = self.max_value.filter(|m| n.unwrap() > *m as f64) {
            let m = t.t(&format!("{CLASS}.TOOLARGE"), "Value cannot be greater than {maxValue}", &[("maxValue", max.to_string())]);
            result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
}
