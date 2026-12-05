//! `Egulias\EmailValidator\Warning\CFWSWithFWS`

use super::warning::Warning;

pub const CODE: i64 = 18;

pub fn new() -> Warning {
    Warning::new(CODE, "Folding whites space followed by folding white space".to_string(), 0)
}
