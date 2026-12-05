//! `Egulias\EmailValidator\Result\Reason\DotAtEnd`

use super::reason::Reason;

pub const CODE: i32 = 142;

pub fn new() -> Reason {
    Reason::new(142, "Dot at the end".to_string())
}
