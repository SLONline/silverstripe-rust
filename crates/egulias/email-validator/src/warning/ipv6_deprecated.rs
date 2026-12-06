//! `Egulias\EmailValidator\Warning\IPV6Deprecated`

use super::warning::Warning;

/// `IPV6Deprecated::CODE`.
pub const CODE: i64 = 13;

/// `new IPV6Deprecated()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated form of IPV6".to_string(), 5321)
}
