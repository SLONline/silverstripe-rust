//! `Egulias\EmailValidator\Result\Reason\CharNotAllowed`

use super::reason::Reason;

pub const CODE: i32 = 1;

pub fn new() -> Reason {
    Reason::new(1, "Character not allowed".to_string())
}
