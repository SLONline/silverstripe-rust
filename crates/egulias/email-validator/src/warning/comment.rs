//! `Egulias\EmailValidator\Warning\Comment`

use super::warning::Warning;

pub const CODE: i64 = 17;

pub fn new() -> Warning {
    Warning::new(CODE, "Comments found in this email".to_string(), 0)
}
