//! `SilverStripe\\Core\\Validation\\FieldValidation\\TimeFieldValidator` – a DateFieldValidator for `H:i:s`.

use super::date_field_validator::DateFieldValidator;
use crate::php_serialize::PhpValue;

/// `TimeFieldValidator`: constructs a `DateFieldValidator` for `H:i:s`.
pub struct TimeFieldValidator;

impl TimeFieldValidator {
    /// DateFieldValidator::__construct() with getFormat() = `H:i:s`
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        name: &str,
        value: PhpValue,
        min_value: Option<String>,
        max_value: Option<String>,
        converter: Option<Box<dyn Fn(&str) -> Option<String>>>,
    ) -> DateFieldValidator {
        let mut v = DateFieldValidator::new(name, value, min_value, max_value, converter);
        v.format = "H:i:s";
        v.message = ("SilverStripe\\Core\\Validation\\FieldValidation\\TimeFieldValidator.INVALID", "Invalid time");
        v
    }
}
