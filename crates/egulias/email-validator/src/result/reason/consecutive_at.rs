//! `Egulias\EmailValidator\Result\Reason\ConsecutiveAt`

use super::reason::Reason;

pub const CODE: i32 = 128;

pub fn new() -> Reason {
    Reason::new(128, "@ found after another @".to_string())
}
