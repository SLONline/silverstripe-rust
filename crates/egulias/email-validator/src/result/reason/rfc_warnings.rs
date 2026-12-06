//! `Egulias\EmailValidator\Result\Reason\RFCWarnings`

use super::reason::Reason;

/// The code of `RFCWarnings` (getCode()).
pub const CODE: i32 = 997;

/// `new RFCWarnings()`.
pub fn new() -> Reason {
    Reason::new(997, "Warnings found after validating".to_string())
}
