//! `Egulias\EmailValidator\Result\Reason\UnclosedComment`

use super::reason::Reason;

pub const CODE: i32 = 146;

pub fn new() -> Reason {
    Reason::new(146, "No closing comment token found".to_string())
}
