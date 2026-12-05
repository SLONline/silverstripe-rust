//! `Egulias\EmailValidator\Warning\IPV6Deprecated`

use super::warning::Warning;

pub const CODE: i64 = 13;

pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated form of IPV6".to_string(), 5321)
}
