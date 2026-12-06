//! `Egulias\EmailValidator\Result\Reason\UnclosedComment`

use super::reason::Reason;

/// The code of `UnclosedComment` (getCode()).
pub const CODE: i32 = 146;

/// `new UnclosedComment()`.
pub fn new() -> Reason {
    Reason::new(146, "No closing comment token found".to_string())
}
