//! `Egulias\EmailValidator\Result\Reason\NoLocalPart`

use super::reason::Reason;

/// The code of `NoLocalPart` (getCode()).
pub const CODE: i32 = 130;

/// `new NoLocalPart()`.
pub fn new() -> Reason {
    Reason::new(130, "No local part".to_string())
}
