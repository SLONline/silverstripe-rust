//! silverstripe/framework Validation: ValidationResult (serialized into the session by
//! Form::setSessionValidationResult()) and RequiredFieldsValidator.

pub mod composite_validator;
pub mod required_fields_validator;
pub mod validator;


pub use crate::core::validation::validation_result::*;
use crate::php_serialize::PhpValue;

/// RequiredFieldsValidator::php() – `(name, title)` of required fields, checked against the form data
pub fn required_fields(result: &mut ValidationResult, required: &[(&str, &str)], data: &PhpValue) {
    for (name, title) in required {
        let value = match data.get(name) {
            Some(PhpValue::Str(s)) => s.clone(),
            Some(PhpValue::Int(i)) => i.to_string(),
            _ => String::new(),
        };
        if value.trim().is_empty() {
            let label = if title.is_empty() { name } else { title };
            result.add_field_error(name, &format!("\"{label}\" is required"), "required");
        }
    }
}

