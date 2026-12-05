//! `Egulias\EmailValidator\Warning\IPV6DoubleColon`

use super::warning::Warning;

pub const CODE: i64 = 73;

pub fn new() -> Warning {
    Warning::new(CODE, "Double colon found after IPV6 tag".to_string(), 5322)
}
