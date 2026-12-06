//! `HTMLPurifier_AttrTransform_ImgSpace`: pre-transform that changes deprecated hspace and vspace
//! attributes to CSS

use crate::attr_transform::{confiscate_attr, isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Level, PArray};

/// `HTMLPurifier_AttrTransform_ImgSpace`
#[derive(Clone)]
pub struct ImgSpace {
    attr: String,
}

fn css(attr: &str) -> Option<[&'static str; 2]> {
    match attr {
        "hspace" => Some(["left", "right"]),
        "vspace" => Some(["top", "bottom"]),
        _ => None,
    }
}

impl ImgSpace {
    /// `new HTMLPurifier_AttrTransform_ImgSpace($attr)`
    pub fn new(attr: &str) -> Self {
        if css(attr).is_none() {
            php::trigger_error(format!("{} is not valid space attribute", php::htmlspecialchars(attr, php::Quotes::Both)), Level::UserNotice);
        }
        ImgSpace { attr: attr.to_string() }
    }
}

impl AttrTransform for ImgSpace {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, &self.attr) {
            return attr;
        }
        let width = confiscate_attr(&mut attr, &self.attr).unwrap_or_default();
        // some validation could happen here
        let suffixes = match css(&self.attr) {
            None => return attr,
            Some(s) => s,
        };
        let mut style = String::new();
        for suffix in suffixes {
            style.push_str(&format!("margin-{suffix}:{}px;", value_str(&width)));
        }
        prepend_css(&mut attr, &style);
        attr
    }
}
