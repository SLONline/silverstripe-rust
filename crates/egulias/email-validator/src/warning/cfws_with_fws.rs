//! `Egulias\EmailValidator\Warning\CFWSWithFWS`

use super::warning::Warning;

/// `CFWSWithFWS::CODE`.
pub const CODE: i64 = 18;

/// `new CFWSWithFWS()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Folding whites space followed by folding white space".to_string(), 0)
}
