//! `Egulias\EmailValidator\Result\Reason\SpoofEmail`

use super::reason::Reason;

pub const CODE: i32 = 298;

pub fn new() -> Reason {
    Reason::new(298, "The email contains mixed UTF8 chars that makes it suspicious".to_string())
}
