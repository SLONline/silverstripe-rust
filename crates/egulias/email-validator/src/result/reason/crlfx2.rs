//! `Egulias\EmailValidator\Result\Reason\CRLFX2`

use super::reason::Reason;

/// The code of `CRLFX2` (getCode()).
pub const CODE: i32 = 148;

/// `new CRLFX2()`.
pub fn new() -> Reason {
    Reason::new(148, "CR  LF tokens found twice".to_string())
}
