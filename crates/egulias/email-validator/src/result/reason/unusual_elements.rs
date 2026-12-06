//! `Egulias\EmailValidator\Result\Reason\UnusualElements`

use super::reason::Reason;

/// The code of `UnusualElements` (getCode()).
pub const CODE: i32 = 201;

/// the element found is appended
pub fn new(element: &str) -> Reason {
    Reason::new(201, format!("Unusual element found, wourld render invalid in majority of cases. Element found: {element}"))
}
