//! `SilverStripe\\Core\\Validation\\FieldValidation\\DatetimeFieldValidator` – a DateFieldValidator for `Y-m-d H:i:s`.

use super::date_field_validator::DateFieldValidator;
use crate::php_serialize::PhpValue;

/// `DatetimeFieldValidator`: constructs a `DateFieldValidator` for `Y-m-d H:i:s`.
pub struct DatetimeFieldValidator;

impl DatetimeFieldValidator {
    /// DateFieldValidator::__construct() with getFormat() = `Y-m-d H:i:s`
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        name: &str,
        value: PhpValue,
        min_value: Option<String>,
        max_value: Option<String>,
        converter: Option<Box<dyn Fn(&str) -> Option<String>>>,
    ) -> DateFieldValidator {
        let mut v = DateFieldValidator::new(name, value, min_value, max_value, converter);
        v.format = "Y-m-d H:i:s";
        v.message = ("SilverStripe\\Core\\Validation\\FieldValidation\\DatetimeFieldValidator.INVALID", "Invalid date/time");
        v
    }
}
