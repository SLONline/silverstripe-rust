//! `Egulias\EmailValidator\Warning\EmailTooLong`

use super::warning::Warning;

pub const CODE: i64 = 66;

pub fn new() -> Warning {
    Warning::new(CODE, format!("Email is too long, exceeds {}", crate::email_parser::EMAIL_MAX_LENGTH), 0)
}
