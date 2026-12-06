//! `SilverStripe\Core\Validation\ConstraintValidator` – a value checked against Symfony validator
//! constraints, the violations as a ValidationResult (field errors when a field name is given).
//! The constraints the framework uses (Url, Ip, Locale, Email) are emulated in
//! field_validation::symfony_field_validators::is_valid().

use super::field_validation::symfony_field_validators::{is_valid, Constraint};
use super::validation_result::ValidationResult;
use crate::php_serialize::PhpValue;

/// A constraint with its violation message (`new Url(message: …)`)
pub type ConstraintWithMessage = (Constraint, String);

/// `SilverStripe\Core\Validation\ConstraintValidator`: validates a value against (emulated) Symfony constraints.
pub struct ConstraintValidator;

impl ConstraintValidator {
    /// validate(mixed $value, Constraint|array $constraints, string $fieldName = '')
    pub fn validate(value: &PhpValue, constraints: &[ConstraintWithMessage], field_name: &str) -> Result<ValidationResult, String> {
        if constraints.is_empty() {
            return Err("$constraints must not be an empty array".into());
        }
        let mut result = ValidationResult::new();
        // Symfony's string constraints pass null and ''; other values are cast to string
        let s = match value {
            PhpValue::Null => return Ok(result),
            v => v.to_php_string(),
        };
        for (constraint, message) in constraints {
            if !is_valid(*constraint, &s) {
                if !field_name.is_empty() {
                    result.add_field_error(field_name, message, "error");
                } else {
                    result.add_error(message, "error");
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn violations_as_errors() {
        let c = vec![(Constraint::Url, "Invalid URL".to_string())];
        assert_eq!(ConstraintValidator::validate(&PhpValue::Int(1), &[], "").unwrap_err(), "$constraints must not be an empty array");
        assert!(ConstraintValidator::validate(&PhpValue::str("https://x.com"), &c, "U").unwrap().is_valid());
        assert!(ConstraintValidator::validate(&PhpValue::str(""), &c, "U").unwrap().is_valid());
        let r = ConstraintValidator::validate(&PhpValue::str("nope"), &c, "U").unwrap();
        assert!(!r.is_valid());
        assert_eq!(r.messages[0].field_name, "U");
        assert_eq!(r.messages[0].message, "Invalid URL");
    }
}
