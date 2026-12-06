//! `Egulias\EmailValidator\Result\Reason\DomainHyphened`

use super::reason::Reason;

/// The code of `DomainHyphened` (getCode()).
pub const CODE: i32 = 144;

/// DetailedReason: PHP keeps the details but does not describe them
pub fn new(_details: &str) -> Reason {
    Reason::new(144, "S_HYPHEN found in domain".to_string())
}
