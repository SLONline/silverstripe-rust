//! `Egulias\EmailValidator\Result\Reason\LocalOrReservedDomain`

use super::reason::Reason;

/// The code of `LocalOrReservedDomain` (getCode()).
pub const CODE: i32 = 153;

/// `new LocalOrReservedDomain()`.
pub fn new() -> Reason {
    Reason::new(153, "Local, mDNS or reserved domain (RFC2606, RFC6762)".to_string())
}
