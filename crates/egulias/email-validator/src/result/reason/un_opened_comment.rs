//! `Egulias\EmailValidator\Result\Reason\UnOpenedComment`

use super::reason::Reason;

/// The code of `UnOpenedComment` (getCode()).
pub const CODE: i32 = 152;

/// `new UnOpenedComment()`.
pub fn new() -> Reason {
    Reason::new(152, "Missing opening comment parentheses - https://tools.ietf.org/html/rfc5322#section-3.2.2".to_string())
}
