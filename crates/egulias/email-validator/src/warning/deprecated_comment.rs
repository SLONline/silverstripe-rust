//! `Egulias\EmailValidator\Warning\DeprecatedComment`

use super::warning::Warning;

/// `DeprecatedComment::CODE`.
pub const CODE: i64 = 37;

/// `new DeprecatedComment()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated comments".to_string(), 0)
}
