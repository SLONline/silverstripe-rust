//! `Egulias\EmailValidator\Warning\IPV6BadChar`

use super::warning::Warning;

pub const CODE: i64 = 74;

pub fn new() -> Warning {
    Warning::new(CODE, "Bad char in IPV6 domain literal".to_string(), 5322)
}
