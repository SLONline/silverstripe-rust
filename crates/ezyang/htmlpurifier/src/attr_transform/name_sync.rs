//! `HTMLPurifier_AttrTransform_NameSync`: post-transform that performs validation to the name attribute;
//! if it is present with an equivalent id attribute, it is passed through; otherwise validation is
//! performed.

use crate::attr_def::html::id::ID;
use crate::attr_def::AttrDef;
use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_NameSync`
#[derive(Clone, Default)]
pub struct NameSync {
    /// the ID validator
    pub id_def: ID,
}

impl NameSync {
    /// `new HTMLPurifier_AttrTransform_NameSync()`
    pub fn new() -> Self {
        NameSync { id_def: ID::new(false) }
    }
}

impl AttrTransform for NameSync {
    fn transform(&self, mut attr: PArray<String>, config: &Config, context: &Context) -> PArray<String> {
        if !isset(&attr, "name") {
            return attr;
        }
        let name = attr.get_s("name").cloned().unwrap();
        if isset(&attr, "id") && attr.get_s("id") == Some(&name) {
            return attr;
        }
        match self.id_def.validate(value_str(&name), config, context) {
            None => {
                attr.remove_s("name");
            }
            Some(r) => attr.set("name", r),
        }
        attr
    }
}
