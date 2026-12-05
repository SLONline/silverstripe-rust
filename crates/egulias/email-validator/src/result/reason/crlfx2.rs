//! `Egulias\EmailValidator\Result\Reason\CRLFX2`

use super::reason::Reason;

pub const CODE: i32 = 148;

pub fn new() -> Reason {
    Reason::new(148, "CR  LF tokens found twice".to_string())
}
