//! `SilverStripe\Core\Validation\FieldValidation\SymfonyFieldValidatorInterface` (interface) – a
//! field validator that also checks Symfony constraints (Url, Ip, Locale, Email field validators).

use crate::core::validation::constraint_validator::ConstraintWithMessage;
use crate::view::i18n::Translator;

/// `SymfonyFieldValidatorInterface`: a field validator that also checks Symfony constraints.
pub trait SymfonyFieldValidatorInterface {
    /// getConstraint(): Constraint|array (with the translated violation messages)
    fn get_constraint(&self, t: &Translator) -> Vec<ConstraintWithMessage>;
}
