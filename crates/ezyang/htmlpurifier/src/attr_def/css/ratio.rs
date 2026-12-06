//! `HTMLPurifier_AttrDef_CSS_Ratio`: validates a ratio as defined by the CSS spec.

use crate::attr_def::css::number::Number;
use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_CSS_Ratio`
#[derive(Clone, Default)]
pub struct Ratio {
    base: AttrDefBase,
}

impl Ratio {
    /// `new HTMLPurifier_AttrDef_CSS_Ratio()`
    pub fn new() -> Self {
        Ratio::default()
    }
}

impl AttrDef for Ratio {
    crate::attr_def_common!();
    fn validate(&self, ratio: &str, _config: &Config, _context: &Context) -> Option<String> {
        let ratio = parse_cdata(ratio);
        let parts: Vec<&str> = ratio.splitn(2, '/').collect();
        let num = Number::new(false);
        if parts.len() == 1 {
            return num.validate_number(parts[0]);
        }
        let num1 = num.validate_number(parts[0])?;
        let num2 = num.validate_number(parts[1])?;
        Some(format!("{num1}/{num2}"))
    }
}
