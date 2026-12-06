//! `Egulias\EmailValidator\Result\Reason\CharNotAllowed`

use super::reason::Reason;

/// The code of `CharNotAllowed` (getCode()).
pub const CODE: i32 = 1;

/// `new CharNotAllowed()`.
pub fn new() -> Reason {
    Reason::new(1, "Character not allowed".to_string())
}
