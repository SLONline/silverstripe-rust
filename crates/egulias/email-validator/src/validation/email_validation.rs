//! `Egulias\EmailValidator\Validation\EmailValidation`

use crate::email_lexer::EmailLexer;
use crate::result::InvalidEmail;
use crate::warning::Warning;

/// `EmailValidation`: a validation an email can be checked with.
pub trait EmailValidation {
    /// Returns true if the given email is valid.
    fn is_valid(&mut self, email: &str, email_lexer: &mut EmailLexer) -> bool;
    /// Returns the validation error.
    fn get_error(&self) -> Option<InvalidEmail>;
    /// Returns the validation warnings.
    fn get_warnings(&self) -> Vec<Warning>;
}
