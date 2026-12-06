//! `HTMLPurifier_AttrTransform_BoolToCSS`: pre-transform that changes converts a boolean attribute to
//! fixed CSS

use crate::attr_transform::{isset, prepend_css, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_BoolToCSS`
#[derive(Clone)]
pub struct BoolToCSS {
    /// Name of boolean attribute that is trigger.
    attr: String,
    /// CSS declarations to add to style, needs trailing semicolon.
    css: String,
}

impl BoolToCSS {
    /// `new HTMLPurifier_AttrTransform_BoolToCSS($attr, $css)`
    pub fn new(attr: &str, css: &str) -> Self {
        BoolToCSS { attr: attr.to_string(), css: css.to_string() }
    }
}

impl AttrTransform for BoolToCSS {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, &self.attr) {
            return attr;
        }
        attr.remove_s(&self.attr);
        prepend_css(&mut attr, &self.css);
        attr
    }
}
