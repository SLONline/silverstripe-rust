//! `Egulias\EmailValidator\Warning\LocalTooLong`

use super::warning::Warning;

pub const CODE: i64 = 64;

pub fn new() -> Warning {
    Warning::new(CODE, "Local part is too long, exceeds 64 chars (octets)".to_string(), 5322)
}
