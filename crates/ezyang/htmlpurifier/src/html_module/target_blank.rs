//! `HTMLPurifier_HTMLModule_TargetBlank`: module adds the target_blank attribute transformation to a tags.

use std::rc::Rc;

use crate::attr_transform::target_blank::TargetBlank as TargetBlankTransform;
use crate::config::Config;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_TargetBlank`
pub struct TargetBlank {
    base: HTMLModuleBase,
}

impl TargetBlank {
    /// `new HTMLPurifier_HTMLModule_TargetBlank()`
    pub fn new() -> Self {
        TargetBlank { base: HTMLModuleBase::named("TargetBlank") }
    }
}

impl Default for TargetBlank {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for TargetBlank {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let a = self.base.add_blank_element("a");
        a.attr_transform_post.push(Rc::new(TargetBlankTransform::new()));
    }
}
