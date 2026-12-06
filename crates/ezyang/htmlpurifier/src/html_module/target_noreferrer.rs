//! `HTMLPurifier_HTMLModule_TargetNoreferrer`: module adds the rel=noreferrer attribute transformation to a tags.

use std::rc::Rc;

use crate::attr_transform::target_noreferrer::TargetNoreferrer as TargetNoreferrerTransform;
use crate::config::Config;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_TargetNoreferrer`
pub struct TargetNoreferrer {
    base: HTMLModuleBase,
}

impl TargetNoreferrer {
    /// `new HTMLPurifier_HTMLModule_TargetNoreferrer()`
    pub fn new() -> Self {
        TargetNoreferrer { base: HTMLModuleBase::named("TargetNoreferrer") }
    }
}

impl Default for TargetNoreferrer {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for TargetNoreferrer {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let a = self.base.add_blank_element("a");
        a.attr_transform_post.push(Rc::new(TargetNoreferrerTransform));
    }
}
