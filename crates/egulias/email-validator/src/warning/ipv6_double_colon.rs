//! `Egulias\EmailValidator\Warning\IPV6DoubleColon`

use super::warning::Warning;

/// `IPV6DoubleColon::CODE`.
pub const CODE: i64 = 73;

/// `new IPV6DoubleColon()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Double colon found after IPV6 tag".to_string(), 5322)
}
