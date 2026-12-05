//! `Egulias\EmailValidator\Result\Reason\ConsecutiveDot`

use super::reason::Reason;

pub const CODE: i32 = 132;

pub fn new() -> Reason {
    Reason::new(132, "Concecutive DOT found".to_string())
}
