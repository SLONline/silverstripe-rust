//! `Egulias\EmailValidator\Result\Reason\CommentsInIDRight`

use super::reason::Reason;

pub const CODE: i32 = 400;

pub fn new() -> Reason {
    Reason::new(400, "Comments are not allowed in IDRight for message-id".to_string())
}
