//! `HTMLPurifier_AttrTransform_Background`: pre-transform that changes proprietary background attribute
//! to CSS.

use crate::attr_transform::{confiscate_attr, isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_Background`
#[derive(Clone, Default)]
pub struct Background;

impl AttrTransform for Background {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, "background") {
            return attr;
        }
        let background = confiscate_attr(&mut attr, "background").unwrap_or_default();
        // some validation should happen here
        prepend_css(&mut attr, &format!("background-image:url({});", value_str(&background)));
        attr
    }
}
