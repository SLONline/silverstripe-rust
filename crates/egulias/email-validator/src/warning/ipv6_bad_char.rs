//! `Egulias\EmailValidator\Warning\IPV6BadChar`

use super::warning::Warning;

/// `IPV6BadChar::CODE`.
pub const CODE: i64 = 74;

/// `new IPV6BadChar()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Bad char in IPV6 domain literal".to_string(), 5322)
}
