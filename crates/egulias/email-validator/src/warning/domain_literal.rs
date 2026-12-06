//! `Egulias\EmailValidator\Warning\DomainLiteral`

use super::warning::Warning;

/// `DomainLiteral::CODE`.
pub const CODE: i64 = 70;

/// `new DomainLiteral()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Domain Literal".to_string(), 5322)
}
