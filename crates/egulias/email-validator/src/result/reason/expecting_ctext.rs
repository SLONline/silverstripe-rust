//! `Egulias\EmailValidator\Result\Reason\ExpectingCTEXT`

use super::reason::Reason;

/// The code of `ExpectingCTEXT` (getCode()).
pub const CODE: i32 = 139;

/// `new ExpectingCTEXT()`.
pub fn new() -> Reason {
    Reason::new(139, "Expecting CTEXT".to_string())
}
