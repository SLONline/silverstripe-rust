//! `HTMLPurifier_AttrDef_Clone`: dummy AttrDef that mimics another AttrDef, BUT it generates clones
//! with make.

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_Clone`
#[derive(Clone)]
pub struct Clone_ {
    base: AttrDefBase,
    /// What we're cloning.
    clone: AttrDefRef,
}

impl Clone_ {
    /// `new HTMLPurifier_AttrDef_Clone($clone)`
    pub fn new(clone: AttrDefRef) -> Self {
        Clone_ { base: AttrDefBase::default(), clone }
    }
}

impl AttrDef for Clone_ {
    crate::attr_def_common!();
    fn validate(&self, v: &str, config: &Config, context: &Context) -> Option<String> {
        self.clone.validate(v, config, context)
    }
    fn make(&self, _this: &AttrDefRef, _string: &str) -> AttrDefRef {
        self.clone.clone_def()
    }
}
