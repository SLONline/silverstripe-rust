//! `SilverStripe\Core\Validation\FieldValidation\DateFieldValidator` – a `Y-m-d` string within min/max.
//! TimeFieldValidator and DatetimeFieldValidator only change getFormat() / getMessage().

use chrono::{NaiveDate, NaiveDateTime};

use super::field_validator::{FieldValidator, FieldValidatorBase};
use super::string_field_validator::{self, StringFieldValidator};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

const CLASS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\DateFieldValidator";

/// `DateFieldValidator`: a date string in `format`, optionally within min/max.
pub struct DateFieldValidator {
    /// The parent StringFieldValidator.
    pub string_field_validator: StringFieldValidator,
    /// The earliest allowed value (in `format`).
    pub min_value: Option<String>,
    /// The latest allowed value (in `format`).
    pub max_value: Option<String>,
    /// DateField::getFieldValidatorConverter() (internal → frontend format)
    pub converter: Option<Box<dyn Fn(&str) -> Option<String>>>,
    /// getFormat()
    pub format: &'static str,
    /// getMessage(): `(_t key, default)`
    pub message: (&'static str, &'static str),
}

impl DateFieldValidator {
    /// `__construct($name, $value, $minValue, $maxValue, $converter)`: a `Y-m-d` validator.
    pub fn new(name: &str, value: PhpValue, min_value: Option<String>, max_value: Option<String>, converter: Option<Box<dyn Fn(&str) -> Option<String>>>) -> Self {
        DateFieldValidator {
            string_field_validator: StringFieldValidator::new(name, value, None, None),
            min_value,
            max_value,
            converter,
            format: "Y-m-d",
            message: ("SilverStripe\\Core\\Validation\\FieldValidation\\DateFieldValidator.INVALID", "Invalid date"),
        }
    }

    /// DateFieldValidator::dateToTimestamp()
    fn date_to_timestamp(&self, date: &str) -> Option<NaiveDateTime> {
        date_parse_from_format(self.format, date)
    }
}

/// `date_parse_from_format($format, $date)` without errors or warnings, for the formats of the date validators
/// (`Y`, `m`, `d`, `H`, `i`, `s` and literal characters); a missing date part is 2000-01-01
pub fn date_parse_from_format(format: &str, date: &str) -> Option<NaiveDateTime> {
    let b = date.as_bytes();
    let mut pos = 0usize;
    let digits = |min: usize, max: usize, pos: &mut usize| -> Option<u32> {
        let start = *pos;
        while *pos < b.len() && *pos - start < max && b[*pos].is_ascii_digit() {
            *pos += 1;
        }
        if *pos - start < min {
            return None;
        }
        date[start..*pos].parse().ok()
    };
    let (mut y, mut mo, mut d, mut h, mut mi, mut s) = (2000i32, 1u32, 1u32, 0u32, 0u32, 0u32);
    for c in format.chars() {
        match c {
            'Y' => y = digits(1, 4, &mut pos)? as i32,
            'm' => mo = digits(1, 2, &mut pos)?,
            'd' => d = digits(1, 2, &mut pos)?,
            'H' => h = digits(1, 2, &mut pos)?,
            'i' => mi = digits(2, 2, &mut pos)?,
            's' => s = digits(2, 2, &mut pos)?,
            _ => {
                if date[pos..].starts_with(c) {
                    pos += c.len_utf8();
                } else {
                    return None;
                }
            }
        }
    }
    if pos != b.len() {
        return None;
    }
    NaiveDate::from_ymd_opt(y, mo, d)?.and_hms_opt(h, mi, s)
}

/// DateFieldValidator::dateToTimestamp() with `Y-m-d`
pub fn date_to_timestamp(date: &str) -> Option<NaiveDate> {
    date_parse_from_format("Y-m-d", date).map(|d| d.date())
}

impl FieldValidator for DateFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.string_field_validator.base
    }
    /// DateFieldValidator::validateValue()
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let mut result = string_field_validator::validate_value(&self.string_field_validator, t);
        if !result.is_valid() {
            return result;
        }
        let name = &self.base().name;
        let Some(ts) = self.date_to_timestamp(&self.base().value.to_php_string()) else {
            result.add_field_error_cast(name, &t.t(self.message.0, self.message.1, &[]), TYPE_ERROR, CAST_TEXT);
            return result;
        };
        let convert = |v: &str| self.converter.as_ref().and_then(|c| c(v)).filter(|s| !s.is_empty()).unwrap_or_else(|| v.to_string());
        let min = self.min_value.as_deref().and_then(|m| self.date_to_timestamp(m).map(|d| (m, d)));
        let max = self.max_value.as_deref().and_then(|m| self.date_to_timestamp(m).map(|d| (m, d)));
        if let Some((m, d)) = min.filter(|(_, d)| ts < *d) {
            let _ = d;
            let msg = t.t(&format!("{CLASS}.TOOSMALL"), "Value cannot be older than {minValue}", &[("minValue", convert(m))]);
            result.add_field_error_cast(name, &msg, TYPE_ERROR, CAST_TEXT);
        } else if let Some((m, _)) = max.filter(|(_, d)| ts > *d) {
            let msg = t.t(&format!("{CLASS}.TOOLARGE"), "Value cannot be newer than {maxValue}", &[("maxValue", convert(m))]);
            result.add_field_error_cast(name, &msg, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
}
