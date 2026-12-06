//! `Egulias\EmailValidator\Result\Reason\EmptyReason`

use super::reason::Reason;

/// The code of `EmptyReason` (getCode()).
pub const CODE: i32 = 0;

/// `new EmptyReason()`.
pub fn new() -> Reason {
    Reason::new(0, "Empty reason".to_string())
}
