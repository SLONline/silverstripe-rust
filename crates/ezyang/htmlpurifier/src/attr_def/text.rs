//! `HTMLPurifier_AttrDef_Text`: validates arbitrary text according to the HTML spec.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_Text`
#[derive(Clone, Default)]
pub struct Text {
    base: AttrDefBase,
}

impl Text {
    /// `new HTMLPurifier_AttrDef_Text()`
    pub fn new() -> Self {
        Text::default()
    }
}

impl AttrDef for Text {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        Some(parse_cdata(string))
    }
}
