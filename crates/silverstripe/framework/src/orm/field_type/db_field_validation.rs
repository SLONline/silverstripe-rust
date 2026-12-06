//! DBField::validate() – the `$field_validators` config of each DBField class (merged down the class
//! hierarchy, parent validators first), run with the default (English) translator.

use super::db_field::{DBField, FieldClass};
use crate::core::validation::field_validation::date_field_validator::DateFieldValidator;
use crate::core::validation::field_validation::datetime_field_validator::DatetimeFieldValidator;
use crate::core::validation::field_validation::decimal_field_validator::DecimalFieldValidator;
use crate::core::validation::field_validation::email_field_validator::EmailFieldValidator;
use crate::core::validation::field_validation::field_validator::FieldValidator;
use crate::core::validation::field_validation::int_field_validator::{BooleanFieldValidator, IntFieldValidator, YearFieldValidator};
use crate::core::validation::field_validation::multi_option_field_validator::MultiOptionFieldValidator;
use crate::core::validation::field_validation::numeric_field_validator::NumericFieldValidator;
use crate::core::validation::field_validation::option_field_validator::OptionFieldValidator;
use crate::core::validation::field_validation::string_field_validator::StringFieldValidator;
use crate::core::validation::field_validation::symfony_field_validators::{Constraint, SymfonyFieldValidator};
use crate::core::validation::field_validation::time_field_validator::TimeFieldValidator;
use crate::core::validation::field_validation::{field_validator::FieldValidatorBase, int_field_validator};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// DBYear::MIN_YEAR
pub const YEAR_MIN: i64 = 1901;
/// DBYear::MAX_YEAR
pub const YEAR_MAX: i64 = 2155;

/// NumericNonStringFieldValidator (DBFloat / DBDouble)
pub(crate) struct NumericNonString(pub(crate) NumericFieldValidator);

impl FieldValidator for NumericNonString {
    fn base(&self) -> &FieldValidatorBase {
        &self.0.base
    }
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        int_field_validator::numeric_non_string(&self.0, t)
    }
}

/// bcmath's well-formed number: optional sign, digits, optional fraction
fn bc_well_formed(s: &str) -> bool {
    if s.is_empty() {
        // an empty string is zero to bcmath
        return true;
    }
    let d = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (int, frac) = d.split_once('.').unwrap_or((d, ""));
    !(int.is_empty() && frac.is_empty()) && int.bytes().all(|b| b.is_ascii_digit()) && frac.bytes().all(|b| b.is_ascii_digit())
}

/// `bccomp($a, $b)` of two well-formed integers-with-fraction strings
fn bccomp(a: &str, b: &str) -> std::cmp::Ordering {
    let norm = |s: &str| -> (bool, String, String) {
        let neg = s.starts_with('-');
        let d = s.trim_start_matches(['+', '-']);
        let (i, f) = d.split_once('.').unwrap_or((d, ""));
        let i = i.trim_start_matches('0').to_string();
        let f = f.trim_end_matches('0').to_string();
        let zero = i.is_empty() && f.is_empty();
        (neg && !zero, i, f)
    };
    let (an, ai, af) = norm(a);
    let (bn, bi, bf) = norm(b);
    let mag = ai.len().cmp(&bi.len()).then_with(|| ai.cmp(&bi)).then_with(|| {
        let w = af.len().max(bf.len());
        format!("{af:0<w$}").cmp(&format!("{bf:0<w$}"))
    });
    match (an, bn) {
        (false, true) => std::cmp::Ordering::Greater,
        (true, false) => std::cmp::Ordering::Less,
        (false, false) => mag,
        (true, true) => mag.reverse(),
    }
}

/// BigIntFieldValidator: bccomp() range checks of string values, then IntFieldValidator over the DBBigInt range
pub(crate) fn big_int(name: &str, value: &PhpValue, t: &Translator) -> Result<ValidationResult, String> {
    let (min, max) = (i64::MIN, i64::MAX);
    let mut result = ValidationResult::new();
    if value.is_null() {
        return Ok(result);
    }
    if let PhpValue::Str(s) = value {
        if !bc_well_formed(s) {
            return Err("ValueError: bccomp(): Argument #1 ($num1) is not well-formed".into());
        }
        const NS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\NumericFieldValidator";
        if bccomp(s, &min.to_string()).is_lt() {
            let m = t.t(&format!("{NS}.TOOSMALL"), "Value cannot be less than {minValue}", &[("minValue", min.to_string())]);
            result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
        }
        if bccomp(s, &max.to_string()).is_gt() {
            let m = t.t(&format!("{NS}.TOOLARGE"), "Value cannot be greater than {maxValue}", &[("maxValue", max.to_string())]);
            result.add_field_error_cast(name, &m, TYPE_ERROR, CAST_TEXT);
        }
    }
    let int = IntFieldValidator::new(name, value.clone(), Some(min), Some(max));
    result.combine_and(&int_field_validator::int_validate_value(&int.numeric, t));
    Ok(result)
}

impl DBField {
    /// DBMultiEnum::getValueForValidation(): a comma separated string is validated as its parts
    fn multi_enum_value(&self) -> PhpValue {
        match &self.value {
            PhpValue::Str(s) => PhpValue::list(s.split(',').map(PhpValue::str).collect()),
            v => v.clone(),
        }
    }

    /// DBField::validate(); `Err` is the error a validator throws (bccomp() of a malformed DBBigInt string)
    pub fn try_validate(&self) -> Result<ValidationResult, String> {
        let t = Translator::default();
        if let Some(o) = self.object() {
            return o.validate_with(&t);
        }
        let name = self.name.as_str();
        let v = || self.value.clone();
        let options = |o: &[String]| o.iter().map(|s| PhpValue::str(s.as_str())).collect::<Vec<_>>();
        let string = |max: Option<usize>| -> Box<dyn FieldValidator> { Box::new(StringFieldValidator::new(name, v(), None, max.map(|m| m as i64))) };
        let validators: Vec<Box<dyn FieldValidator>> = match &self.class {
            FieldClass::Varchar(size) | FieldClass::HTMLVarchar(size) => vec![string(Some(*size))],
            FieldClass::Text | FieldClass::HTMLText | FieldClass::ClassName => vec![string(None)],
            FieldClass::Email => vec![string(Some(255)), Box::new(EmailFieldValidator::new(name, v()))],
            FieldClass::Url => vec![string(Some(255)), Box::new(SymfonyFieldValidator::new(name, v(), Constraint::Url))],
            FieldClass::Ip => vec![string(Some(255)), Box::new(SymfonyFieldValidator::new(name, v(), Constraint::Ip))],
            FieldClass::Locale => vec![string(Some(16)), Box::new(SymfonyFieldValidator::new(name, v(), Constraint::Locale))],
            FieldClass::Enum(o) => vec![string(None), Box::new(OptionFieldValidator::new(name, v(), options(o)))],
            FieldClass::MultiEnum(o) => vec![Box::new(MultiOptionFieldValidator::new(name, self.multi_enum_value(), options(o)))],
            FieldClass::PrimaryKey | FieldClass::Int => vec![Box::new(IntFieldValidator::new(name, v(), None, None))],
            FieldClass::ForeignKey => vec![Box::new(IntFieldValidator::new(name, v(), Some(0), None))],
            FieldClass::BigInt => return big_int(name, &self.value, &t),
            FieldClass::Year => vec![Box::new(YearFieldValidator::new(name, v(), Some(YEAR_MIN), Some(YEAR_MAX)))],
            FieldClass::Boolean => vec![Box::new(BooleanFieldValidator::new(name, v()))],
            FieldClass::Decimal | FieldClass::Currency => {
                let (whole, decimal) = self.decimal_sizes();
                vec![Box::new(DecimalFieldValidator::new(name, v(), whole, decimal, None, None))]
            }
            FieldClass::Percentage => {
                let (whole, decimal) = self.decimal_sizes();
                vec![Box::new(DecimalFieldValidator::new(name, v(), whole, decimal, Some(0), Some(1)))]
            }
            FieldClass::Float | FieldClass::Double => vec![Box::new(NumericNonString(NumericFieldValidator::new(name, v(), None, None)))],
            FieldClass::Date => vec![Box::new(DateFieldValidator::new(name, v(), None, None, None))],
            FieldClass::Datetime => vec![Box::new(DatetimeFieldValidator::new(name, v(), None, None, None))],
            FieldClass::Time => vec![Box::new(TimeFieldValidator::new(name, v(), None, None, None))],
            FieldClass::Other(_) => vec![],
        };
        let mut result = ValidationResult::new();
        for validator in validators {
            result.combine_and(&validator.validate(&t));
        }
        Ok(result)
    }

    /// (wholeSize, decimalSize): `Decimal(9,2)` defaults, `Currency(9,2)`, `Percentage(precision = 4)` is (precision + 1, precision)
    pub fn decimal_sizes(&self) -> (i64, i64) {
        let args: Vec<i64> = self.args.split(',').filter_map(|a| a.trim().parse().ok()).collect();
        match self.class {
            FieldClass::Percentage => {
                let p = args.first().copied().filter(|p| *p != 0).unwrap_or(4);
                (p + 1, p)
            }
            _ => (args.first().copied().unwrap_or(9), args.get(1).copied().unwrap_or(2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{bc_well_formed, bccomp};
    use std::cmp::Ordering::*;

    #[test]
    fn bc() {
        assert!(bc_well_formed("12.50") && bc_well_formed("+5") && bc_well_formed("-.5") && bc_well_formed("5."));
        assert!(!bc_well_formed("1e5") && bc_well_formed("") && !bc_well_formed("abc") && !bc_well_formed("."));
        assert_eq!(bccomp("99999999999999999999", "9223372036854775807"), Greater);
        assert_eq!(bccomp("-99999999999999999999", "-9223372036854775808"), Less);
        assert_eq!(bccomp("12.50", "12.5"), Equal);
        assert_eq!(bccomp("-0", "0"), Equal);
    }
}
