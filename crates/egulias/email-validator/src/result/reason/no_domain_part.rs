//! `Egulias\EmailValidator\Result\Reason\NoDomainPart`

use super::reason::Reason;

pub const CODE: i32 = 131;

pub fn new() -> Reason {
    Reason::new(131, "No domain part found".to_string())
}
