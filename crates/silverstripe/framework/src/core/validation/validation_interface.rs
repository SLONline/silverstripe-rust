//! `SilverStripe\Core\Validation\ValidationInterface` (interface) – something that validates itself

use super::validation_result::ValidationResult;

/// `SilverStripe\Core\Validation\ValidationInterface`: an object that validates itself.
pub trait ValidationInterface {
    /// validate()
    fn validate(&self) -> ValidationResult;
}
