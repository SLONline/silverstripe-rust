//! `HTMLPurifier_AttrTransform_BgColor`: pre-transform that changes deprecated bgcolor attribute to CSS.

use crate::attr_transform::{confiscate_attr, isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_BgColor`
#[derive(Clone, Default)]
pub struct BgColor;

impl AttrTransform for BgColor {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, "bgcolor") {
            return attr;
        }
        let bgcolor = confiscate_attr(&mut attr, "bgcolor").unwrap_or_default();
        // some validation should happen here
        prepend_css(&mut attr, &format!("background-color:{};", value_str(&bgcolor)));
        attr
    }
}
