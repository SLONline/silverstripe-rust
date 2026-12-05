//! `Egulias\EmailValidator\Warning\IPV6ColonStart`

use super::warning::Warning;

pub const CODE: i64 = 76;

pub fn new() -> Warning {
    Warning::new(CODE, ":: found at the start of the domain literal".to_string(), 5322)
}
