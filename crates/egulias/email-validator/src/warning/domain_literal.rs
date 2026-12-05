//! `Egulias\EmailValidator\Warning\DomainLiteral`

use super::warning::Warning;

pub const CODE: i64 = 70;

pub fn new() -> Warning {
    Warning::new(CODE, "Domain Literal".to_string(), 5322)
}
