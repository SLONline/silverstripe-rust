//! `Egulias\EmailValidator\Result\Reason\DotAtStart`

use super::reason::Reason;

/// The code of `DotAtStart` (getCode()).
pub const CODE: i32 = 141;

/// `new DotAtStart()`.
pub fn new() -> Reason {
    Reason::new(141, "Starts with a DOT".to_string())
}
