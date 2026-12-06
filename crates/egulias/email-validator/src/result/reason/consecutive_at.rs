//! `Egulias\EmailValidator\Result\Reason\ConsecutiveAt`

use super::reason::Reason;

/// The code of `ConsecutiveAt` (getCode()).
pub const CODE: i32 = 128;

/// `new ConsecutiveAt()`.
pub fn new() -> Reason {
    Reason::new(128, "@ found after another @".to_string())
}
