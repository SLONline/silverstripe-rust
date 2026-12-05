//! `Egulias\EmailValidator\Result\Reason\NoLocalPart`

use super::reason::Reason;

pub const CODE: i32 = 130;

pub fn new() -> Reason {
    Reason::new(130, "No local part".to_string())
}
