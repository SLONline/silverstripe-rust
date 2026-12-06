//! `Egulias\EmailValidator\Warning\EmailTooLong`

use super::warning::Warning;

/// `EmailTooLong::CODE`.
pub const CODE: i64 = 66;

/// `new EmailTooLong()`.
pub fn new() -> Warning {
    Warning::new(CODE, format!("Email is too long, exceeds {}", crate::email_parser::EMAIL_MAX_LENGTH), 0)
}
