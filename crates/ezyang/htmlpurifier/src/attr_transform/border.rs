//! `HTMLPurifier_AttrTransform_Border`: pre-transform that changes deprecated border attribute to CSS.

use crate::attr_transform::{confiscate_attr, isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_Border`
#[derive(Clone, Default)]
pub struct Border;

impl AttrTransform for Border {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, "border") {
            return attr;
        }
        let border_width = confiscate_attr(&mut attr, "border").unwrap_or_default();
        // some validation should happen here
        prepend_css(&mut attr, &format!("border:{}px solid;", value_str(&border_width)));
        attr
    }
}
