//! `HTMLPurifier_AttrTransform_Input`: performs miscellaneous cross attribute validation and filtering
//! for input elements. This is meant to be a post-transform.

use crate::attr_def::html::pixels::Pixels;
use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrTransform_Input`
#[derive(Clone, Default)]
pub struct Input {
    pixels: Pixels,
}

impl Input {
    /// `new HTMLPurifier_AttrTransform_Input()`
    pub fn new() -> Self {
        Input { pixels: Pixels::new(None) }
    }
}

impl AttrTransform for Input {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        let t = if !isset(&attr, "type") { "text".to_string() } else { php::strtolower(value_str(attr.get_s("type").unwrap())) };
        if isset(&attr, "checked") && t != "radio" && t != "checkbox" {
            attr.remove_s("checked");
        }
        if isset(&attr, "maxlength") && t != "text" && t != "password" {
            attr.remove_s("maxlength");
        }
        if isset(&attr, "size") && t != "text" && t != "password" {
            let size = value_str(attr.get_s("size").unwrap()).to_string();
            match self.pixels.validate_pixels(&size) {
                None => {
                    attr.remove_s("size");
                }
                Some(r) => attr.set("size", r),
            }
        }
        if isset(&attr, "src") && t != "image" {
            attr.remove_s("src");
        }
        if !isset(&attr, "value") && (t == "radio" || t == "checkbox") {
            attr.set("value", String::new());
        }
        attr
    }
}
