//! `HTMLPurifier_HTMLModule_TargetNoopener`: module adds the rel=noopener attribute transformation to a tags.

use std::rc::Rc;

use crate::attr_transform::target_noopener::TargetNoopener as TargetNoopenerTransform;
use crate::config::Config;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_TargetNoopener`
pub struct TargetNoopener {
    base: HTMLModuleBase,
}

impl TargetNoopener {
    /// `new HTMLPurifier_HTMLModule_TargetNoopener()`
    pub fn new() -> Self {
        TargetNoopener { base: HTMLModuleBase::named("TargetNoopener") }
    }
}

impl Default for TargetNoopener {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for TargetNoopener {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let a = self.base.add_blank_element("a");
        a.attr_transform_post.push(Rc::new(TargetNoopenerTransform));
    }
}
