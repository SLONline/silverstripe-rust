//! `Egulias\EmailValidator\Result\Reason\CRLFAtTheEnd`

use super::reason::Reason;

/// The code of `CRLFAtTheEnd` (getCode()).
pub const CODE: i32 = 149;

/// `new CRLFAtTheEnd()`.
pub fn new() -> Reason {
    Reason::new(149, "CRLF at the end".to_string())
}
