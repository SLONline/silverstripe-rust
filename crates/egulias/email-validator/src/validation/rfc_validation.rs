//! `Egulias\EmailValidator\Validation\RFCValidation` – the EmailParser's result and warnings.

use super::email_validation::EmailValidation;
use crate::email_lexer::EmailLexer;
use crate::email_parser::EmailParser;
use crate::result::{EmailResult, InvalidEmail};
use crate::warning::Warning;

/// `RFCValidation`.
#[derive(Default)]
pub struct RFCValidation {
    warnings: Vec<Warning>,
    error: Option<InvalidEmail>,
}

impl RFCValidation {
    /// `new RFCValidation()`.
    pub fn new() -> RFCValidation {
        RFCValidation::default()
    }
}

impl EmailValidation for RFCValidation {
    /// isValid(): no exception reaches here in Rust (the parsers return their failures)
    fn is_valid(&mut self, email: &str, email_lexer: &mut EmailLexer) -> bool {
        let mut parser = EmailParser::new(email_lexer);
        let result = parser.parse(email);
        self.warnings = parser.get_warnings().values();
        if let EmailResult::Invalid(invalid) = result {
            self.error = Some(invalid);
            return false;
        }
        true
    }

    fn get_error(&self) -> Option<InvalidEmail> {
        self.error.clone()
    }

    fn get_warnings(&self) -> Vec<Warning> {
        self.warnings.clone()
    }
}
