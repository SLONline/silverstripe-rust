//! `HTMLPurifier_AttrDef_CSS_Length`: represents a Length as defined by CSS.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::length::Length as LengthValue;

/// `HTMLPurifier_AttrDef_CSS_Length`
#[derive(Clone, Default)]
pub struct Length {
    base: AttrDefBase,
    min: Option<LengthValue>,
    max: Option<LengthValue>,
}

impl Length {
    /// `new HTMLPurifier_AttrDef_CSS_Length($min, $max)`: minimum and maximum lengths (e.g. '0', '1200px')
    pub fn new(min: Option<&str>, max: Option<&str>) -> Self {
        Length { base: AttrDefBase::default(), min: min.map(LengthValue::make), max: max.map(LengthValue::make) }
    }
    /// `validate()` without configuration
    pub fn validate_length(&self, string: &str) -> Option<String> {
        let string = parse_cdata(string);
        // Optimizations
        if string.is_empty() {
            return None;
        }
        if string == "0" {
            return Some("0".into());
        }
        if string.len() == 1 {
            return None;
        }
        let length = LengthValue::make(&string);
        if !length.is_valid() {
            return None;
        }
        if let Some(min) = &self.min {
            let c = length.compare_to(Some(min))?;
            if c < 0.0 {
                return None;
            }
        }
        if let Some(max) = &self.max {
            let c = length.compare_to(Some(max))?;
            if c > 0.0 {
                return None;
            }
        }
        length.to_string()
    }
}

impl AttrDef for Length {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_length(string)
    }
}
