//! `Egulias\EmailValidator\Warning\Comment`

use super::warning::Warning;

/// `Comment::CODE`.
pub const CODE: i64 = 17;

/// `new Comment()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Comments found in this email".to_string(), 0)
}
