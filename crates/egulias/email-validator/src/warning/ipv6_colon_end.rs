//! `Egulias\EmailValidator\Warning\IPV6ColonEnd`

use super::warning::Warning;

pub const CODE: i64 = 77;

pub fn new() -> Warning {
    Warning::new(CODE, ":: found at the end of the domain literal".to_string(), 5322)
}
