//! `Egulias\EmailValidator\Result\Reason\ExceptionFound`

use super::reason::Reason;

pub const CODE: i32 = 999;

/// the exception's getMessage()
pub fn new(message: &str) -> Reason {
    Reason::new(999, message.to_string())
}
