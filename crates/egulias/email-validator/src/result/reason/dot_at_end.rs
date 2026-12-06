//! `Egulias\EmailValidator\Result\Reason\DotAtEnd`

use super::reason::Reason;

/// The code of `DotAtEnd` (getCode()).
pub const CODE: i32 = 142;

/// `new DotAtEnd()`.
pub fn new() -> Reason {
    Reason::new(142, "Dot at the end".to_string())
}
