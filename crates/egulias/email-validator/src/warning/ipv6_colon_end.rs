//! `Egulias\EmailValidator\Warning\IPV6ColonEnd`

use super::warning::Warning;

/// `IPV6ColonEnd::CODE`.
pub const CODE: i64 = 77;

/// `new IPV6ColonEnd()`.
pub fn new() -> Warning {
    Warning::new(CODE, ":: found at the end of the domain literal".to_string(), 5322)
}
