//! `Egulias\EmailValidator\Result\Reason\LabelTooLong`

use super::reason::Reason;

pub const CODE: i32 = 245;

pub fn new() -> Reason {
    Reason::new(245, "Domain \"label\" is longer than 63 characters".to_string())
}
