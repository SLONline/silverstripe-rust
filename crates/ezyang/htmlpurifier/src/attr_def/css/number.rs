//! `HTMLPurifier_AttrDef_CSS_Number`: validates a number as defined by the CSS spec.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_Number`
#[derive(Clone, Default)]
pub struct Number {
    base: AttrDefBase,
    /// Indicates whether or not only positive values are allowed.
    non_negative: bool,
}

impl Number {
    /// `new HTMLPurifier_AttrDef_CSS_Number($non_negative)`
    pub fn new(non_negative: bool) -> Self {
        Number { base: AttrDefBase::default(), non_negative }
    }

    /// `validate()` (configuration and context are not used: Length calls it with false for both)
    pub fn validate_number(&self, number: &str) -> Option<String> {
        let number = parse_cdata(number);
        if number.is_empty() {
            return None;
        }
        if number == "0" {
            return Some("0".into());
        }
        let mut sign = "";
        let mut number = number.as_str();
        match number.as_bytes()[0] {
            b'-' => {
                if self.non_negative {
                    return None;
                }
                sign = "-";
                number = &number[1..];
            }
            b'+' => number = &number[1..],
            _ => {}
        }
        if php::ctype_digit(number) {
            let number = php::ltrim_chars(number, "0");
            return Some(if !number.is_empty() { format!("{sign}{number}") } else { "0".into() });
        }
        // Period is the only non-numeric character allowed
        if !number.contains('.') {
            return None;
        }
        let (left, right) = number.split_once('.').unwrap();
        if left.is_empty() && right.is_empty() {
            return None;
        }
        if !left.is_empty() && !php::ctype_digit(left) {
            return None;
        }
        // Remove leading zeros until positive number or a zero stays left
        let left = if !php::ltrim_chars(left, "0").is_empty() { php::ltrim_chars(left, "0") } else { "0" };
        let right = php::rtrim_chars(right, "0");
        if right.is_empty() {
            return Some(if left != "0" && !left.is_empty() { format!("{sign}{left}") } else { "0".into() });
        } else if !php::ctype_digit(right) {
            return None;
        }
        Some(format!("{sign}{left}.{right}"))
    }
}

impl AttrDef for Number {
    crate::attr_def_common!();
    fn validate(&self, number: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_number(number)
    }
}
