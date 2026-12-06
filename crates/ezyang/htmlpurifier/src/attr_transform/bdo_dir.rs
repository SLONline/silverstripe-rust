//! `HTMLPurifier_AttrTransform_BdoDir`: post-trasnform that ensures that bdo tags have the dir attribute
//! set.

use crate::attr_transform::{isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_BdoDir`
#[derive(Clone, Default)]
pub struct BdoDir;

impl AttrTransform for BdoDir {
    fn transform(&self, mut attr: PArray<String>, config: &Config, _context: &Context) -> PArray<String> {
        if isset(&attr, "dir") {
            return attr;
        }
        attr.set("dir", config.get("Attr.DefaultTextDir").to_php_string());
        attr
    }
}
