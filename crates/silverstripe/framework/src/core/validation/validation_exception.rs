//! `SilverStripe\Core\Validation\ValidationException` – an exception that carries a ValidationResult;
//! its message is the first message of the result (with the field, record and class where the
//! additional info is shown)

use super::validation_result::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::core::class_info::ClassInfo;

/// The PHP class name `SilverStripe\Core\Validation\ValidationException`.
pub const CLASS: &str = "SilverStripe\\Core\\Validation\\ValidationException";

/// DataObject::class
const DATA_OBJECT: &str = "SilverStripe\\ORM\\DataObject";

/// `$result` of the constructor: a ValidationResult, a string, or nothing
pub enum ValidationExceptionResult {
    /// A ValidationResult.
    Result(ValidationResult),
    /// A message, made into an error result.
    Message(String),
    /// `null`: an empty (valid) result.
    None,
}

/// `SilverStripe\Core\Validation\ValidationException`: an error carrying a ValidationResult.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationException {
    message: String,
    code: i64,
    result: ValidationResult,
}

impl ValidationException {
    /// __construct($result = null, $code = 0): `show_additional_info` is doShowAdditionalInfo() (the CLI,
    /// or a controller of `show_additional_info_non_cli_controllers`, DevelopmentAdmin)
    pub fn new(result: ValidationExceptionResult, code: i64, show_additional_info: bool) -> ValidationException {
        // Set default message and result
        let mut exception_message = "Validation error".to_string();
        let result = match result {
            ValidationExceptionResult::None => ValidationExceptionResult::Message(exception_message.clone()),
            ValidationExceptionResult::Message(m) if m.is_empty() || m == "0" => ValidationExceptionResult::Message(exception_message.clone()),
            r => r,
        };
        let result = match result {
            ValidationExceptionResult::Result(result) => {
                // Pick first message
                if let Some(message) = result.messages.first() {
                    exception_message = message.message.clone();
                    if show_additional_info {
                        if !message.field_name.is_empty() && message.field_name != "0" {
                            exception_message.push_str(&format!(" - fieldName: {}", message.field_name));
                        }
                        let data_class = result.get_model_class();
                        if Self::is_subclass_of_data_object(data_class) {
                            exception_message.push_str(&format!(", recordID: {}", result.get_record_id().to_php_string()));
                            exception_message.push_str(&format!(", dataClass: {data_class}"));
                        }
                    }
                }
                result
            }
            ValidationExceptionResult::Message(m) => {
                let mut r = ValidationResult::new();
                let _ = r.add_field_error_coded("", &m, TYPE_ERROR, "", CAST_TEXT);
                exception_message = m;
                r
            }
            ValidationExceptionResult::None => unreachable!(),
        };
        ValidationException { message: exception_message, code, result }
    }

    /// is_subclass_of($dataClass, DataObject::class, true)
    fn is_subclass_of_data_object(class: &str) -> bool {
        !class.is_empty()
            && !class.eq_ignore_ascii_case(DATA_OBJECT)
            && ClassInfo::ancestry(class).iter().any(|(lower, _)| lower == &DATA_OBJECT.to_lowercase())
    }

    /// doShowAdditionalInfo() without a current controller: the CLI
    pub fn do_show_additional_info() -> bool {
        crate::control::director::Director::is_cli()
    }

    /// getResult()
    pub fn get_result(&self) -> &ValidationResult {
        &self.result
    }

    /// getMessage()
    pub fn get_message(&self) -> &str {
        &self.message
    }

    /// getCode()
    pub fn get_code(&self) -> i64 {
        self.code
    }
}

impl std::fmt::Display for ValidationException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationException {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_serialize::PhpValue;

    #[test]
    fn messages_like_php() {
        // PHP 8.5 CLI: new ValidationException(...)->getMessage()
        assert_eq!(ValidationException::new(ValidationExceptionResult::None, 0, true).get_message(), "Validation error");
        let e = ValidationException::new(ValidationExceptionResult::Message("Bad".into()), 3, true);
        assert_eq!((e.get_message(), e.get_code(), e.get_result().is_valid()), ("Bad", 3, false));
        let mut r = ValidationResult::new();
        r.set_model_class("SilverStripe\\Security\\Member").set_record_id(PhpValue::Int(7));
        r.add_field_error("Email", "Taken", TYPE_ERROR);
        let e = ValidationException::new(ValidationExceptionResult::Result(r.clone()), 0, true);
        assert_eq!(e.get_message(), "Taken - fieldName: Email, recordID: 7, dataClass: SilverStripe\\Security\\Member");
        assert_eq!(ValidationException::new(ValidationExceptionResult::Result(r), 0, false).get_message(), "Taken");
        assert_eq!(ValidationException::new(ValidationExceptionResult::Result(ValidationResult::new()), 0, true).get_message(), "Validation error");
    }
}
