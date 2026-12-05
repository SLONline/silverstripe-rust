//! `Egulias\EmailValidator\Result\Reason\EmptyReason`

use super::reason::Reason;

pub const CODE: i32 = 0;

pub fn new() -> Reason {
    Reason::new(0, "Empty reason".to_string())
}
