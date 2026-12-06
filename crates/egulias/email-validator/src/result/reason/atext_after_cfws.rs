//! `Egulias\EmailValidator\Result\Reason\AtextAfterCFWS`

use super::reason::Reason;

/// The code of `AtextAfterCFWS` (getCode()).
pub const CODE: i32 = 133;

/// `new AtextAfterCFWS()`.
pub fn new() -> Reason {
    Reason::new(133, "ATEXT found after CFWS".to_string())
}
