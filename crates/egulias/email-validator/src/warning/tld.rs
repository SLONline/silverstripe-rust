//! `Egulias\EmailValidator\Warning\TLD`

use super::warning::Warning;

/// `TLD::CODE`.
pub const CODE: i64 = 9;

/// `new TLD()`.
pub fn new() -> Warning {
    Warning::new(CODE, "RFC5321, TLD".to_string(), 0)
}
