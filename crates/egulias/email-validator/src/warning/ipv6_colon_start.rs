//! `Egulias\EmailValidator\Warning\IPV6ColonStart`

use super::warning::Warning;

/// `IPV6ColonStart::CODE`.
pub const CODE: i64 = 76;

/// `new IPV6ColonStart()`.
pub fn new() -> Warning {
    Warning::new(CODE, ":: found at the start of the domain literal".to_string(), 5322)
}
