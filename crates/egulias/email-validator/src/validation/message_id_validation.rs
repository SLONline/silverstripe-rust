//! `Egulias\EmailValidator\Validation\MessageIDValidation` – the MessageIDParser's result and warnings.

use super::email_validation::EmailValidation;
use crate::email_lexer::EmailLexer;
use crate::message_id_parser::MessageIDParser;
use crate::result::{EmailResult, InvalidEmail};
use crate::warning::Warning;

/// `MessageIDValidation`.
#[derive(Default)]
pub struct MessageIDValidation {
    warnings: Vec<Warning>,
    error: Option<InvalidEmail>,
}

impl MessageIDValidation {
    /// `new MessageIDValidation()`.
    pub fn new() -> MessageIDValidation {
        MessageIDValidation::default()
    }
}

impl EmailValidation for MessageIDValidation {
    /// isValid(): no exception reaches here in Rust (the parsers return their failures)
    fn is_valid(&mut self, email: &str, email_lexer: &mut EmailLexer) -> bool {
        let mut parser = MessageIDParser::new(email_lexer);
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
