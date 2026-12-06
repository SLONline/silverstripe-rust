//! `Egulias\EmailValidator\Result\Reason\DomainAcceptsNoMail`

use super::reason::Reason;

/// The code of `DomainAcceptsNoMail` (getCode()).
pub const CODE: i32 = 154;

/// `new DomainAcceptsNoMail()`.
pub fn new() -> Reason {
    Reason::new(154, "Domain accepts no mail (Null MX, RFC7505)".to_string())
}
