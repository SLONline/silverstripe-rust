//! `Egulias\EmailValidator\Warning\QuotedString`

use super::warning::Warning;

/// `QuotedString::CODE`.
pub const CODE: i64 = 11;

/// `new QuotedString($prevToken, $postToken)`.
pub fn new(prev_token: &str, post_token: &str) -> Warning {
    Warning::new(CODE, format!("Quoted String found between {prev_token} and {post_token}"), 0)
}
