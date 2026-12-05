//! `Egulias\EmailValidator\Result\Reason\ExpectingCTEXT`

use super::reason::Reason;

pub const CODE: i32 = 139;

pub fn new() -> Reason {
    Reason::new(139, "Expecting CTEXT".to_string())
}
