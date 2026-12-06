//! `Egulias\EmailValidator\Warning\IPV6GroupCount`

use super::warning::Warning;

/// `IPV6GroupCount::CODE`.
pub const CODE: i64 = 72;

/// `new IPV6GroupCount()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Group count is not IPV6 valid".to_string(), 5322)
}
