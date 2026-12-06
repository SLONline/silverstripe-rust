//! `Egulias\EmailValidator\Validation\NoRFCWarningsValidation` – RFCValidation that also fails on
//! any warning.

use super::email_validation::EmailValidation;
use super::rfc_validation::RFCValidation;
use crate::email_lexer::EmailLexer;
use crate::result::reason::rfc_warnings;
use crate::result::InvalidEmail;
use crate::warning::Warning;

/// `NoRFCWarningsValidation`.
#[derive(Default)]
pub struct NoRFCWarningsValidation {
    parent: RFCValidation,
    error: Option<InvalidEmail>,
}

impl NoRFCWarningsValidation {
    /// `new NoRFCWarningsValidation()`.
    pub fn new() -> NoRFCWarningsValidation {
        NoRFCWarningsValidation::default()
    }
}

impl EmailValidation for NoRFCWarningsValidation {
    fn is_valid(&mut self, email: &str, email_lexer: &mut EmailLexer) -> bool {
        if !self.parent.is_valid(email, email_lexer) {
            return false;
        }

        if self.get_warnings().is_empty() {
            return true;
        }

        self.error = Some(InvalidEmail::new(rfc_warnings::new(), ""));

        false
    }

    fn get_error(&self) -> Option<InvalidEmail> {
        self.error.clone().or_else(|| self.parent.get_error())
    }

    fn get_warnings(&self) -> Vec<Warning> {
        self.parent.get_warnings()
    }
}
