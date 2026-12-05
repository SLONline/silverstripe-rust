//! `Egulias\EmailValidator\Result\Reason\CRLFAtTheEnd`

use super::reason::Reason;

pub const CODE: i32 = 149;

pub fn new() -> Reason {
    Reason::new(149, "CRLF at the end".to_string())
}
