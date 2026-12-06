//! `Egulias\EmailValidator\Warning\CFWSNearAt`

use super::warning::Warning;

/// `CFWSNearAt::CODE`.
pub const CODE: i64 = 49;

/// `new CFWSNearAt()`.
pub fn new() -> Warning {
    Warning::new(CODE, "Deprecated folding white space near @".to_string(), 0)
}
