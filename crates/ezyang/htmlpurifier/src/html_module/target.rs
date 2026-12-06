//! `HTMLPurifier_HTMLModule_Target`: XHTML 1.1 Target Module, defines target attribute in link elements.

use std::rc::Rc;

use crate::attr_def::html::frame_target::FrameTarget;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Target`
pub struct Target {
    base: HTMLModuleBase,
}

impl Target {
    /// `new HTMLPurifier_HTMLModule_Target()`
    pub fn new() -> Self {
        Target { base: HTMLModuleBase::named("Target") }
    }
}

impl Default for Target {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Target {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let elements = ["a"];
        for name in elements {
            let e = self.base.add_blank_element(name);
            let mut attr = PArray::new();
            attr.set("target", AttrSpec::Def(Rc::new(FrameTarget::new())));
            e.attr = attr;
        }
    }
}
