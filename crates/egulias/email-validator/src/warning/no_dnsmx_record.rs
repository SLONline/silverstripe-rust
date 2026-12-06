//! `Egulias\EmailValidator\Warning\NoDNSMXRecord`

use super::warning::Warning;

/// `NoDNSMXRecord::CODE`.
pub const CODE: i64 = 6;

/// `new NoDNSMXRecord()`.
pub fn new() -> Warning {
    Warning::new(CODE, "No MX DSN record was found for this email".to_string(), 5321)
}
