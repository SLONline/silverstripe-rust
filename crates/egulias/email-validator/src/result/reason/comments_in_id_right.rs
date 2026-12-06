//! `Egulias\EmailValidator\Result\Reason\CommentsInIDRight`

use super::reason::Reason;

/// The code of `CommentsInIDRight` (getCode()).
pub const CODE: i32 = 400;

/// `new CommentsInIDRight()`.
pub fn new() -> Reason {
    Reason::new(400, "Comments are not allowed in IDRight for message-id".to_string())
}
