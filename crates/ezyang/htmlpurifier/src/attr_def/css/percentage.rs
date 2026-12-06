//! `HTMLPurifier_AttrDef_CSS_Percentage`: validates a Percentage as defined by the CSS spec.

use crate::attr_def::css::number::Number;
use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_CSS_Percentage`
#[derive(Clone, Default)]
pub struct Percentage {
    base: AttrDefBase,
    /// Instance to defer number validation to.
    number_def: Number,
}

impl Percentage {
    /// `new HTMLPurifier_AttrDef_CSS_Percentage($non_negative)`
    pub fn new(non_negative: bool) -> Self {
        Percentage { base: AttrDefBase::default(), number_def: Number::new(non_negative) }
    }
    /// `validate()` without configuration
    pub fn validate_percentage(&self, string: &str) -> Option<String> {
        let string = parse_cdata(string);
        if string.is_empty() {
            return None;
        }
        let length = string.len();
        if length == 1 {
            return None;
        }
        if string.as_bytes()[length - 1] != b'%' {
            return None;
        }
        let number = &string[..length - 1];
        let number = self.number_def.validate_number(number)?;
        Some(format!("{number}%"))
    }
}

impl AttrDef for Percentage {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_percentage(string)
    }
}
