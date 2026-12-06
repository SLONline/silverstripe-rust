//! `Egulias\EmailValidator\Warning\QuotedPart`

use super::warning::Warning;

/// `QuotedPart::CODE`.
pub const CODE: i64 = 36;

/// `new QuotedPart($prevToken, $postToken)`.
pub fn new(prev_token: &str, post_token: &str) -> Warning {
    Warning::new(CODE, format!("Deprecated Quoted String found between {prev_token} and {post_token}"), 0)
}
