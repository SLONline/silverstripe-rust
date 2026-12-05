//! `Egulias\EmailValidator\Result\Reason\ExpectingDomainLiteralClose`

use super::reason::Reason;

pub const CODE: i32 = 137;

pub fn new() -> Reason {
    Reason::new(137, "Closing bracket ']' for domain literal not found".to_string())
}
