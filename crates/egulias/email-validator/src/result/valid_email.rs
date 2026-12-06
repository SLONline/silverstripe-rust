//! `Egulias\EmailValidator\Result\ValidEmail`

/// `ValidEmail`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValidEmail;

impl ValidEmail {
    /// isValid()
    pub fn is_valid(&self) -> bool {
        true
    }

    /// isInvalid()
    pub fn is_invalid(&self) -> bool {
        false
    }

    /// description()
    pub fn description(&self) -> &'static str {
        "Valid email"
    }

    /// code()
    pub fn code(&self) -> i32 {
        0
    }
}
