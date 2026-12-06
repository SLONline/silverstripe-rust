//! `HTMLPurifier_AttrDef_CSS_TextDecoration`: validates the value for the CSS property text-decoration

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_TextDecoration`
#[derive(Clone, Default)]
pub struct TextDecoration {
    base: AttrDefBase,
}

impl TextDecoration {
    /// `new HTMLPurifier_AttrDef_CSS_TextDecoration()`
    pub fn new() -> Self {
        TextDecoration::default()
    }
}

impl AttrDef for TextDecoration {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        const ALLOWED: &[&str] = &["line-through", "overline", "underline"];
        let string = php::strtolower(&parse_cdata(string));
        if string == "none" {
            return Some(string);
        }
        let mut final_ = String::new();
        for part in string.split(' ') {
            if ALLOWED.contains(&part) {
                final_.push_str(part);
                final_.push(' ');
            }
        }
        let final_ = php::rtrim(&final_);
        if final_.is_empty() {
            return None;
        }
        Some(final_.to_string())
    }
}
