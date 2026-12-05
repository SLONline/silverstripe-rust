//! `Egulias\EmailValidator\Result\Reason\DotAtStart`

use super::reason::Reason;

pub const CODE: i32 = 141;

pub fn new() -> Reason {
    Reason::new(141, "Starts with a DOT".to_string())
}
