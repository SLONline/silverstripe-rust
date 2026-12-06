//! `Egulias\EmailValidator\Result\Reason\ExpectingDomainLiteralClose`

use super::reason::Reason;

/// The code of `ExpectingDomainLiteralClose` (getCode()).
pub const CODE: i32 = 137;

/// `new ExpectingDomainLiteralClose()`.
pub fn new() -> Reason {
    Reason::new(137, "Closing bracket ']' for domain literal not found".to_string())
}
