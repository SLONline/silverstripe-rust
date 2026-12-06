//! `HTMLPurifier_AttrTransform_Length`: class for handling width/height length attribute
//! transformations to CSS

use crate::attr_transform::{confiscate_attr, isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrTransform_Length`
#[derive(Clone)]
pub struct Length {
    name: String,
    css_name: String,
}

impl Length {
    /// `new HTMLPurifier_AttrTransform_Length($name, $css_name)`
    pub fn new(name: &str, css_name: Option<&str>) -> Self {
        let css_name = match css_name {
            Some(c) if !c.is_empty() && c != "0" => c,
            _ => name,
        };
        Length { name: name.to_string(), css_name: css_name.to_string() }
    }
}

impl AttrTransform for Length {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, &self.name) {
            return attr;
        }
        let mut length = value_str(&confiscate_attr(&mut attr, &self.name).unwrap_or_default()).to_string();
        if php::ctype_digit(&length) {
            length.push_str("px");
        }
        prepend_css(&mut attr, &format!("{}:{length};", self.css_name));
        attr
    }
}
