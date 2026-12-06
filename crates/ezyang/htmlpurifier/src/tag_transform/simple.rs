//! `HTMLPurifier_TagTransform_Simple`: simple transformation, just change tag name to something else,
//! and possibly add some styling. This will cover most of the deprecated tag cases.

use crate::attr_transform::prepend_css;
use crate::config::Config;
use crate::context::Context;
use crate::tag_transform::TagTransform;
use crate::token::Token;

/// `HTMLPurifier_TagTransform_Simple`
#[derive(Clone)]
pub struct Simple {
    transform_to: String,
    style: Option<String>,
}

impl Simple {
    /// `new HTMLPurifier_TagTransform_Simple($transform_to, $style)`
    pub fn new(transform_to: &str, style: Option<&str>) -> Self {
        Simple { transform_to: transform_to.to_string(), style: style.map(String::from) }
    }
}

impl TagTransform for Simple {
    fn transform_to(&self) -> &str {
        &self.transform_to
    }
    fn transform(&self, tag: &Token, _config: &Config, _context: &Context) -> Token {
        let mut new_tag = tag.clone();
        new_tag.name = self.transform_to.clone();
        if let Some(style) = &self.style {
            if new_tag.is_start() || new_tag.is_empty() {
                prepend_css(&mut new_tag.attr, style);
            }
        }
        new_tag
    }
}
