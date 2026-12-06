//! `Egulias\EmailValidator\Result\Reason\NoDomainPart`

use super::reason::Reason;

/// The code of `NoDomainPart` (getCode()).
pub const CODE: i32 = 131;

/// `new NoDomainPart()`.
pub fn new() -> Reason {
    Reason::new(131, "No domain part found".to_string())
}
