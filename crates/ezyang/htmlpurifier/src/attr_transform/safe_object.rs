//! `HTMLPurifier_AttrTransform_SafeObject`: writes default type for all objects. Currently only supports
//! flash.

use crate::attr_transform::{isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_SafeObject`
#[derive(Clone, Default)]
pub struct SafeObject;

impl SafeObject {
    /// `$name`
    pub const NAME: &'static str = "SafeObject";
}

impl AttrTransform for SafeObject {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, "type") {
            attr.set("type", "application/x-shockwave-flash".to_string());
        }
        attr
    }
}
