//! `Egulias\EmailValidator\Result\Reason\UnableToGetDNSRecord`

use super::reason::Reason;

pub const CODE: i32 = 3;

pub fn new() -> Reason {
    Reason::new(3, "Unable to get DNS records for the host".to_string())
}
