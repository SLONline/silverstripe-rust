//! `Egulias\EmailValidator\Result\Reason\ExpectingDTEXT`

use super::reason::Reason;

/// The code of `ExpectingDTEXT` (getCode()).
pub const CODE: i32 = 129;

/// `new ExpectingDTEXT()`.
pub fn new() -> Reason {
    Reason::new(129, "Expecting DTEXT".to_string())
}
