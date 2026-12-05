//! `SilverStripe\Core\Validation` – FieldValidation (the field validators used by FormField::validate()).
//! ValidationResult (forms::validation re-exports it).

pub mod constraint_validator;
pub mod field_validation;
pub mod validation_exception;
pub mod validation_interface;
pub mod validation_result;

pub use validation_result::ValidationResult;
