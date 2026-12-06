//! `Egulias\EmailValidator\Result\Reason\CommaInDomain`

use super::reason::Reason;

/// The code of `CommaInDomain` (getCode()).
pub const CODE: i32 = 200;

/// `new CommaInDomain()`.
pub fn new() -> Reason {
    Reason::new(200, "Comma ',' is not allowed in domain part".to_string())
}
