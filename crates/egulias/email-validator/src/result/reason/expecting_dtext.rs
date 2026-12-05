//! `Egulias\EmailValidator\Result\Reason\ExpectingDTEXT`

use super::reason::Reason;

pub const CODE: i32 = 129;

pub fn new() -> Reason {
    Reason::new(129, "Expecting DTEXT".to_string())
}
