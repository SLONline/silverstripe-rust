//! `Egulias\EmailValidator\Result\Reason\UnclosedQuotedString`

use super::reason::Reason;

pub const CODE: i32 = 145;

pub fn new() -> Reason {
    Reason::new(145, "Unclosed quoted string".to_string())
}
