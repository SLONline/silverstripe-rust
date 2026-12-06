//! `HTMLPurifier_AttrDef_HTML_Pixels`: validates an integer representation of pixels according to the
//! HTML spec.

use std::rc::Rc;

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_HTML_Pixels`
#[derive(Clone, Default)]
pub struct Pixels {
    base: AttrDefBase,
    pub(crate) max: Option<i64>,
}

impl Pixels {
    /// `new HTMLPurifier_AttrDef_HTML_Pixels($max)`
    pub fn new(max: Option<i64>) -> Self {
        Pixels { base: AttrDefBase::default(), max }
    }
    /// `validate()` without configuration
    pub fn validate_pixels(&self, string: &str) -> Option<String> {
        let string = php::trim(string);
        if string == "0" {
            return Some(string.to_string());
        }
        if string.is_empty() {
            return None;
        }
        let length = string.len();
        let string = if php::substr(string, length as i64 - 2, None) == "px" { &string[..length - 2] } else { string };
        if !php::is_numeric(string) {
            return None;
        }
        let int = php::to_int(string);
        if int < 0 {
            return Some("0".into());
        }
        // upper-bound value, extremely high values can crash operating systems, see
        // <http://ha.ckers.org/imagecrash.html>
        // WARNING, above link WILL crash you if you're using Windows
        if let Some(max) = self.max {
            if int > max {
                return Some(max.to_string());
            }
        }
        Some(int.to_string())
    }
}

/// the `$max` of `make($string)`: '' is no maximum
pub(crate) fn make_max(string: &str) -> Option<i64> {
    if string.is_empty() { None } else { Some(php::to_int(string)) }
}

impl AttrDef for Pixels {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_pixels(string)
    }
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        Rc::new(Pixels::new(make_max(string)))
    }
}
