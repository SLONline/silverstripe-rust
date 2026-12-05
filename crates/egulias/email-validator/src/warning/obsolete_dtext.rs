//! `Egulias\EmailValidator\Warning\ObsoleteDTEXT`

use super::warning::Warning;

pub const CODE: i64 = 71;

pub fn new() -> Warning {
    Warning::new(CODE, "Obsolete DTEXT in domain literal".to_string(), 5322)
}
