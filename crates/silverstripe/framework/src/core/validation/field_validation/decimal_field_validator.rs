//! `SilverStripe\Core\Validation\FieldValidation\DecimalFieldValidator` – NumericNonStringFieldValidator plus the
//! digit count of the value rounded to `decimalSize` places.

use super::field_validator::{FieldValidator, FieldValidatorBase};
use super::int_field_validator::numeric_non_string;
use super::numeric_field_validator::NumericFieldValidator;
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_ops::{number_format, php_round};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// `DecimalFieldValidator`: a non-string number that fits `Decimal(wholeSize, decimalSize)`.
pub struct DecimalFieldValidator {
    /// The parent NumericFieldValidator (min/max).
    pub numeric: NumericFieldValidator,
    /// The total number of digits, e.g. 9 for `Decimal(9,2)`.
    pub whole_size: i64,
    /// The digits after the decimal point, e.g. 2 for `Decimal(9,2)`.
    pub decimal_size: i64,
}

impl DecimalFieldValidator {
    /// `__construct($name, $value, $wholeSize, $decimalSize, $minValue, $maxValue)`
    pub fn new(name: &str, value: PhpValue, whole_size: i64, decimal_size: i64, min_value: Option<i64>, max_value: Option<i64>) -> Self {
        DecimalFieldValidator { numeric: NumericFieldValidator::new(name, value, min_value, max_value), whole_size, decimal_size }
    }
}

/// the digits of `round(abs($value), $decimalSize)` written with `$decimalSize` decimals
pub fn digit_count(value: f64, decimal_size: i64) -> usize {
    let rounded = php_round(value.abs(), decimal_size as i32);
    // number_format(..., thousands_separator: '')
    number_format(rounded, decimal_size.max(0) as usize).replace(',', "").len() - 1
}

impl FieldValidator for DecimalFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.numeric.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = numeric_non_string(&self.numeric, t);
        if !result.is_valid() {
            return result;
        }
        let value = self.numeric.base.value.to_float();
        if digit_count(value, self.decimal_size) as i64 > self.whole_size {
            let m = t.t(
                "SilverStripe\\Core\\Validation\\FieldValidation\\DecimalFieldValidator.TOOLARGE",
                "Cannot have more than {wholeSize} digits which includes {decimalSize} decimal places",
                &[("wholeSize", self.whole_size.to_string()), ("decimalSize", self.decimal_size.to_string())],
            );
            result.add_field_error_cast(&self.numeric.base.name, &m, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
}
