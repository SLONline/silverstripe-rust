//! `Egulias\EmailValidator\Warning\AddressLiteral`

use super::warning::Warning;

/// `AddressLiteral::CODE`.
pub const CODE: i64 = 12;

/// `new AddressLiteral()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Address literal in domain part".to_string(), 5321)
}
