//! `Egulias\EmailValidator\Warning\CFWSNearAt`

use super::warning::Warning;

pub const CODE: i64 = 49;

pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated folding white space near @".to_string(), 0)
}
