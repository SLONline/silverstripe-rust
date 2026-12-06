//! `Egulias\EmailValidator\Result\Reason\ConsecutiveDot`

use super::reason::Reason;

/// The code of `ConsecutiveDot` (getCode()).
pub const CODE: i32 = 132;

/// `new ConsecutiveDot()`.
pub fn new() -> Reason {
    Reason::new(132, "Concecutive DOT found".to_string())
}
