//! `HTMLPurifier_TagTransform_Font`: transforms FONT tags to the proper form (SPAN with CSS styling)
//!
//! This transformation takes the three proprietary attributes of FONT and transforms them into their
//! corresponding CSS attributes. These are color, face, and size.
//!
//! Possible enhancement: Instead of converting to proprietary FONT tags, convert to SPAN, and then use CSS
//! to style.

use crate::attr_transform::{isset, value_str};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Key};
use crate::tag_transform::TagTransform;
use crate::token::Token;

/// `HTMLPurifier_TagTransform_Font`
#[derive(Clone, Default)]
pub struct Font;

/// `$_size_lookup`
fn size_lookup(size: &str) -> Option<&'static str> {
    Some(match Key::from_str(size) {
        Key::I(0) | Key::I(1) => "xx-small",
        Key::I(2) => "small",
        Key::I(3) => "medium",
        Key::I(4) => "large",
        Key::I(5) => "x-large",
        Key::I(6) => "xx-large",
        Key::I(7) => "300%",
        Key::I(-1) => "smaller",
        Key::I(-2) => "60%",
        Key::S(s) if s == "+1" => "larger",
        Key::S(s) if s == "+2" => "150%",
        Key::S(s) if s == "+3" => "200%",
        Key::S(s) if s == "+4" => "300%",
        _ => return None,
    })
}

impl TagTransform for Font {
    fn transform_to(&self) -> &str {
        "span"
    }
    fn transform(&self, tag: &Token, _config: &Config, _context: &Context) -> Token {
        if tag.is_end() {
            let mut new_tag = tag.clone();
            new_tag.name = "span".into();
            return new_tag;
        }
        let mut attr = tag.attr.clone();
        let mut prepend_style = String::new();
        // handle color transform
        if isset(&attr, "color") {
            prepend_style.push_str(&format!("color:{};", value_str(attr.get_s("color").unwrap())));
            attr.remove_s("color");
        }
        // handle face transform
        if isset(&attr, "face") {
            prepend_style.push_str(&format!("font-family:{};", value_str(attr.get_s("face").unwrap())));
            attr.remove_s("face");
        }
        // handle size transform
        if isset(&attr, "size") {
            // normalize large numbers
            let size_attr = value_str(attr.get_s("size").unwrap()).to_string();
            let mut size_s = size_attr.clone();
            if !size_attr.is_empty() {
                let first = size_attr.as_bytes()[0];
                if first == b'+' || first == b'-' {
                    let size = php::to_int(&size_attr);
                    if size < -2 {
                        size_s = "-2".into();
                    }
                    if size > 4 {
                        size_s = "+4".into();
                    }
                } else {
                    let size = php::to_int(&size_attr);
                    if size > 7 {
                        size_s = "7".into();
                    }
                }
            }
            if let Some(s) = size_lookup(&size_s) {
                prepend_style.push_str(&format!("font-size:{s};"));
            }
            attr.remove_s("size");
        }
        if !prepend_style.is_empty() {
            let style = if isset(&attr, "style") {
                format!("{prepend_style}{}", value_str(attr.get_s("style").unwrap()))
            } else {
                prepend_style
            };
            attr.set("style", style);
        }
        let mut new_tag = tag.clone();
        new_tag.name = "span".into();
        new_tag.attr = attr;
        new_tag
    }
}
