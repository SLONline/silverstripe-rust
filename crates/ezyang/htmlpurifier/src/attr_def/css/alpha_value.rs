//! `HTMLPurifier_AttrDef_CSS_AlphaValue`

use crate::attr_def::css::number::Number;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_AlphaValue` (extends Number)
#[derive(Clone)]
pub struct AlphaValue {
    base: AttrDefBase,
    parent: Number,
}

impl Default for AlphaValue {
    fn default() -> Self {
        AlphaValue::new()
    }
}

impl AlphaValue {
    /// `new HTMLPurifier_AttrDef_CSS_AlphaValue()`
    pub fn new() -> Self {
        AlphaValue { base: AttrDefBase::default(), parent: Number::new(false) } // opacity is non-negative, but we will clamp it
    }
    /// `validate()` without configuration
    pub fn validate_alpha(&self, number: &str) -> Option<String> {
        let mut result = self.parent.validate_number(number)?;
        let float = php::to_float(&result);
        if float < 0.0 {
            result = "0".into();
        }
        if float > 1.0 {
            result = "1".into();
        }
        Some(result)
    }
}

impl AttrDef for AlphaValue {
    crate::attr_def_common!();
    fn validate(&self, number: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_alpha(number)
    }
}
