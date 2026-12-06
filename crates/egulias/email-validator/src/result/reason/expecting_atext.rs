//! `Egulias\EmailValidator\Result\Reason\ExpectingATEXT`

use super::reason::Reason;

/// The code of `ExpectingATEXT` (getCode()).
pub const CODE: i32 = 137;

/// DetailedReason: the description followed by the details
pub fn new(details: &str) -> Reason {
    Reason::new(137, format!("Expecting ATEXT (Printable US-ASCII). Extended: {details}"))
}
