//! `HTMLPurifier_AttrDef_Integer`: validates an integer.
//!
//! While this class was modeled off the CSS definition, no currently allowed CSS uses this type of
//! integer. This class may be used for HTML attributes, though.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_Integer`
#[derive(Clone)]
pub struct Integer {
    base: AttrDefBase,
    /// Whether or not negative values are allowed.
    negative: bool,
    /// Whether or not zero is allowed.
    zero: bool,
    /// Whether or not positive values are allowed.
    positive: bool,
}

impl Integer {
    /// `new HTMLPurifier_AttrDef_Integer($negative, $zero, $positive)`
    pub fn new(negative: bool, zero: bool, positive: bool) -> Self {
        Integer { base: AttrDefBase::default(), negative, zero, positive }
    }
    /// `validate()` without configuration
    pub fn validate_integer(&self, integer: &str) -> Option<String> {
        let mut integer = parse_cdata(integer);
        if integer.is_empty() {
            return None;
        }
        // we could possibly simply typecast it to integer, but there are certain fringe cases that must not
        // return an integer, and that's fine to be stringent about
        let digits: String;
        if self.negative && integer.as_bytes()[0] == b'-' {
            digits = integer[1..].to_string();
            if digits == "0" {
                integer = "0".into(); // rm minus sign for zero
            }
        } else if self.positive && integer.as_bytes()[0] == b'+' {
            integer = integer[1..].to_string(); // rm unnecessary plus
            digits = integer.clone();
        } else {
            digits = integer.clone();
        }
        // test if it's numeric
        if !php::ctype_digit(&digits) {
            return None;
        }
        // perform scope tests
        let n = php::to_float(&integer);
        if !self.zero && n == 0.0 {
            return None;
        }
        if !self.positive && n > 0.0 {
            return None;
        }
        if !self.negative && n < 0.0 {
            return None;
        }
        Some(integer)
    }
}

impl Default for Integer {
    fn default() -> Self {
        Integer::new(true, true, true)
    }
}

impl AttrDef for Integer {
    crate::attr_def_common!();
    fn validate(&self, integer: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_integer(integer)
    }
}
