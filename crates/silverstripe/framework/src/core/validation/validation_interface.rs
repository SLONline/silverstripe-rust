//! `SilverStripe\Core\Validation\ValidationInterface` (interface) – something that validates itself

use super::validation_result::ValidationResult;

pub trait ValidationInterface {
    /// validate()
    fn validate(&self) -> ValidationResult;
}
