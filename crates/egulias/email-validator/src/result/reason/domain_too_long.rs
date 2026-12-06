//! `Egulias\EmailValidator\Result\Reason\DomainTooLong`

use super::reason::Reason;

/// The code of `DomainTooLong` (getCode()).
pub const CODE: i32 = 244;

/// `new DomainTooLong()`.
pub fn new() -> Reason {
    Reason::new(244, "Domain is longer than 253 characters".to_string())
}
