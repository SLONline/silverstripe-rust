//! `Egulias\EmailValidator\Result\Reason\AtextAfterCFWS`

use super::reason::Reason;

pub const CODE: i32 = 133;

pub fn new() -> Reason {
    Reason::new(133, "ATEXT found after CFWS".to_string())
}
