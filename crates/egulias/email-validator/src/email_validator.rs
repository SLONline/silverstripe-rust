//! `Egulias\EmailValidator\EmailValidator` – an email checked with a validation, keeping its warnings
//! and error.

use crate::email_lexer::EmailLexer;
use crate::result::InvalidEmail;
use crate::validation::EmailValidation;
use crate::warning::Warning;

/// `EmailValidator`.
#[derive(Default)]
pub struct EmailValidator {
    lexer: EmailLexer,
    warnings: Vec<Warning>,
    error: Option<InvalidEmail>,
}

impl EmailValidator {
    /// `new EmailValidator()`.
    pub fn new() -> EmailValidator {
        EmailValidator::default()
    }

    /// isValid($email, $emailValidation)
    pub fn is_valid(&mut self, email: &str, email_validation: &mut dyn EmailValidation) -> bool {
        let is_valid = email_validation.is_valid(email, &mut self.lexer);
        self.warnings = email_validation.get_warnings();
        self.error = email_validation.get_error();

        is_valid
    }

    /// hasWarnings()
    pub fn has_warnings(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// getError()
    pub fn get_error(&self) -> Option<&InvalidEmail> {
        self.error.as_ref()
    }
}
