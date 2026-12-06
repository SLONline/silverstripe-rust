//! `SilverStripe\Core\Validation\FieldValidation\NumericNonStringFieldValidator`, `IntFieldValidator`,
//! `BigIntFieldValidator`, `YearFieldValidator` and `BooleanFieldValidator`.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use super::numeric_field_validator::NumericFieldValidator;
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

const NS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\";

/// DBInt::getMinValue() / getMaxValue()
pub const INT_MIN: i64 = -2147483648;
/// DBInt::getMaxValue()
pub const INT_MAX: i64 = 2147483647;

/// NumericNonStringFieldValidator::validateValue(): NumericFieldValidator plus "not a numeric string"
pub fn numeric_non_string(v: &NumericFieldValidator, t: &Translator) -> ValidationResult {
    let mut result = v.validate_value(t);
    if v.base.value.is_numeric() && matches!(v.base.value, PhpValue::Str(_)) {
        let m = t.t(&format!("{NS}NumericNonStringFieldValidator.WRONGTYPE"), "Must be numeric and not a string", &[]);
        result.add_field_error_cast(&v.base.name, &m, TYPE_ERROR, CAST_TEXT);
    }
    result
}

/// IntFieldValidator (min/max default to the DBInt range)
pub struct IntFieldValidator {
    /// The NumericFieldValidator holding the name, value and range.
    pub numeric: NumericFieldValidator,
}

impl IntFieldValidator {
    /// `__construct($name, $value, $minValue, $maxValue)`: the range defaults to the DBInt range.
    pub fn new(name: &str, value: PhpValue, min_value: Option<i64>, max_value: Option<i64>) -> Self {
        IntFieldValidator { numeric: NumericFieldValidator::new(name, value, Some(min_value.unwrap_or(INT_MIN)), Some(max_value.unwrap_or(INT_MAX))) }
    }
}

/// IntFieldValidator::validateValue()
pub fn int_validate_value(v: &NumericFieldValidator, t: &Translator) -> ValidationResult {
    if !matches!(v.base.value, PhpValue::Int(_)) {
        let mut result = ValidationResult::new();
        let m = t.t(&format!("{NS}IntFieldValidator.WRONGTYPE"), "Must be an integer", &[]);
        result.add_field_error_cast(&v.base.name, &m, TYPE_ERROR, CAST_TEXT);
        return result;
    }
    numeric_non_string(v, t)
}

impl FieldValidator for IntFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.numeric.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        int_validate_value(&self.numeric, t)
    }
}

/// YearFieldValidator: 0 is the special "no year" value
pub struct YearFieldValidator {
    /// The parent IntFieldValidator.
    pub int: IntFieldValidator,
}

impl YearFieldValidator {
    /// `__construct($name, $value, $minValue, $maxValue)`
    pub fn new(name: &str, value: PhpValue, min_value: Option<i64>, max_value: Option<i64>) -> Self {
        YearFieldValidator { int: IntFieldValidator::new(name, value, min_value, max_value) }
    }
}

impl FieldValidator for YearFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.int.numeric.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        if self.int.numeric.base.value == PhpValue::Int(0) {
            return ValidationResult::new();
        }
        int_validate_value(&self.int.numeric, t)
    }
}

/// BooleanFieldValidator
pub struct BooleanFieldValidator {
    /// The shared validator state (name, value, allowNull).
    pub base: FieldValidatorBase,
}

impl BooleanFieldValidator {
    /// `__construct($name, $value)`
    pub fn new(name: &str, value: PhpValue) -> Self {
        BooleanFieldValidator { base: FieldValidatorBase::new(name, value) }
    }
}

impl FieldValidator for BooleanFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        if !matches!(self.base.value, PhpValue::Bool(_)) {
            let m = t.t(&format!("{NS}BooleanFieldValidator.INVALID"), "Invalid value", &[]);
            result.add_field_error_cast(&self.base.name, &m, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
}
