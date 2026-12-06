//! `Egulias\EmailValidator\Result\Reason\CRNoLF`

use super::reason::Reason;

/// The code of `CRNoLF` (getCode()).
pub const CODE: i32 = 150;

/// `new CRNoLF()`.
pub fn new() -> Reason {
    Reason::new(150, "Missing LF after CR".to_string())
}
