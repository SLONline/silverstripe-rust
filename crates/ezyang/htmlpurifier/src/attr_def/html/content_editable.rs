//! `HTMLPurifier_AttrDef_HTML_ContentEditable`

use crate::attr_def::r#enum::Enum;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_HTML_ContentEditable`
#[derive(Clone, Default)]
pub struct ContentEditable {
    base: AttrDefBase,
}

impl ContentEditable {
    /// `new HTMLPurifier_AttrDef_HTML_ContentEditable()`
    pub fn new() -> Self {
        ContentEditable::default()
    }
}

impl AttrDef for ContentEditable {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        let allowed: &[&str] = if config.get_bool("HTML.Trusted") { &["", "true", "false"] } else { &["false"] };
        let e = Enum::new(allowed.iter().copied(), false);
        e.validate_enum(string)
    }
}
