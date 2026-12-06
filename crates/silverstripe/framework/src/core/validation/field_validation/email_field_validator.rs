//! `SilverStripe\Core\Validation\FieldValidation\EmailFieldValidator` – StringFieldValidator plus Symfony's
//! `Email` constraint in strict mode (egulias/email-validator with NoRFCWarningsValidation, the `email-validator` crate).

use super::field_validator::{FieldValidator, FieldValidatorBase};
use super::string_field_validator::{self, StringFieldValidator};
use super::symfony_field_validator_interface::SymfonyFieldValidatorInterface;
use super::symfony_field_validator_trait;
use super::symfony_field_validators::Constraint;
use crate::core::validation::constraint_validator::ConstraintWithMessage;
use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// `EmailFieldValidator`: a string that is a valid email address (strict mode).
pub struct EmailFieldValidator {
    /// The parent StringFieldValidator.
    pub string_field_validator: StringFieldValidator,
}

impl EmailFieldValidator {
    /// `__construct($name, $value)`
    pub fn new(name: &str, value: PhpValue) -> Self {
        EmailFieldValidator { string_field_validator: StringFieldValidator::new(name, value, None, None) }
    }
}

/// Symfony's strict Email check: egulias `(new EmailValidator())->isValid($email, new
/// NoRFCWarningsValidation())`
pub fn is_valid_strict(email: &str) -> bool {
    use email_validator::validation::NoRFCWarningsValidation;
    email_validator::EmailValidator::new().is_valid(email, &mut NoRFCWarningsValidation::new())
}

impl SymfonyFieldValidatorInterface for EmailFieldValidator {
    /// getConstraint(): `new Email(message: …, mode: Email::VALIDATION_MODE_STRICT)`
    fn get_constraint(&self, t: &Translator) -> Vec<ConstraintWithMessage> {
        let m = t.t("SilverStripe\\Core\\Validation\\FieldValidation\\EmailFieldValidator.INVALID", "Invalid email address", &[]);
        vec![(Constraint::Email, m)]
    }
}

impl FieldValidator for EmailFieldValidator {
    fn base(&self) -> &FieldValidatorBase {
        &self.string_field_validator.base
    }
    /// SymfonyFieldValidatorTrait::validateValue() over StringFieldValidator::validateValue()
    fn validate_value(&self, t: &Translator) -> ValidationResult {
        let parent = string_field_validator::validate_value(&self.string_field_validator, t);
        symfony_field_validator_trait::validate_value(self, parent, t)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn strict() {
        for (e, ok) in [
            ("a@b", false), ("a@b.c", true), ("a..b@c.d", false), ("\"a b\"@c.d", false), ("a@[1.2.3.4]", false),
            ("a@-b.c", false), ("a@b.c.", false), ("ñ@b.es", true), ("a'b@c.d", true), ("a@b_c.d", false), ("a@1.2", true),
            ("a(x)@b.c", false), ("a@b.c ", false),
        ] {
            assert_eq!(super::is_valid_strict(e), ok, "{e}");
        }
    }
}
