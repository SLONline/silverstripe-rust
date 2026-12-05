//! `Egulias\EmailValidator\Result\Reason\NoDNSRecord`

use super::reason::Reason;

pub const CODE: i32 = 5;

pub fn new() -> Reason {
    Reason::new(5, "No MX or A DNS record was found for this email".to_string())
}
