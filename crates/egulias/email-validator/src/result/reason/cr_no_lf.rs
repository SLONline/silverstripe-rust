//! `Egulias\EmailValidator\Result\Reason\CRNoLF`

use super::reason::Reason;

pub const CODE: i32 = 150;

pub fn new() -> Reason {
    Reason::new(150, "Missing LF after CR".to_string())
}
