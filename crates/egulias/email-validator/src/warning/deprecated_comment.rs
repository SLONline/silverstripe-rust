//! `Egulias\EmailValidator\Warning\DeprecatedComment`

use super::warning::Warning;

pub const CODE: i64 = 37;

pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated comments".to_string(), 0)
}
