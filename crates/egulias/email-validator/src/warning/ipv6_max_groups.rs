//! `Egulias\EmailValidator\Warning\IPV6MaxGroups`

use super::warning::Warning;

pub const CODE: i64 = 75;

pub fn new() -> Warning {
    Warning::new(CODE, "Reached the maximum number of IPV6 groups allowed".to_string(), 5321)
}
