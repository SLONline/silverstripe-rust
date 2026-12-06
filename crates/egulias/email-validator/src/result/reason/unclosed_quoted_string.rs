//! `Egulias\EmailValidator\Result\Reason\UnclosedQuotedString`

use super::reason::Reason;

/// The code of `UnclosedQuotedString` (getCode()).
pub const CODE: i32 = 145;

/// `new UnclosedQuotedString()`.
pub fn new() -> Reason {
    Reason::new(145, "Unclosed quoted string".to_string())
}
