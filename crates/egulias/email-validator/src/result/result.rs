//! `Egulias\EmailValidator\Result\Result` – a ValidEmail or an InvalidEmail.

use super::invalid_email::InvalidEmail;
use super::valid_email::ValidEmail;

/// `Result`: the outcome of parsing or validating an email.
#[derive(Clone, Debug, PartialEq)]
pub enum EmailResult {
    /// A ValidEmail.
    Valid(ValidEmail),
    /// An InvalidEmail.
    Invalid(InvalidEmail),
}

impl EmailResult {
    /// new ValidEmail()
    pub fn valid() -> EmailResult {
        EmailResult::Valid(ValidEmail)
    }

    /// new InvalidEmail($reason, $token)
    pub fn invalid(reason: super::reason::Reason, token: &str) -> EmailResult {
        EmailResult::Invalid(InvalidEmail::new(reason, token))
    }

    /// isValid()
    pub fn is_valid(&self) -> bool {
        matches!(self, EmailResult::Valid(_))
    }

    /// isInvalid()
    pub fn is_invalid(&self) -> bool {
        !self.is_valid()
    }

    /// description()
    pub fn description(&self) -> String {
        match self {
            EmailResult::Valid(v) => v.description().to_string(),
            EmailResult::Invalid(i) => i.description(),
        }
    }

    /// code()
    pub fn code(&self) -> i32 {
        match self {
            EmailResult::Valid(v) => v.code(),
            EmailResult::Invalid(i) => i.code(),
        }
    }
}
