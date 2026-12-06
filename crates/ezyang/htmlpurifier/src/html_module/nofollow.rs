//! `HTMLPurifier_HTMLModule_Nofollow`: module adds the nofollow attribute transformation to a tags. It
//! is enabled by HTML.Nofollow

use std::rc::Rc;

use crate::attr_transform::nofollow::Nofollow as NofollowTransform;
use crate::config::Config;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Nofollow`
pub struct Nofollow {
    base: HTMLModuleBase,
}

impl Nofollow {
    /// `new HTMLPurifier_HTMLModule_Nofollow()`
    pub fn new() -> Self {
        Nofollow { base: HTMLModuleBase::named("Nofollow") }
    }
}

impl Default for Nofollow {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Nofollow {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let a = self.base.add_blank_element("a");
        a.attr_transform_post.push(Rc::new(NofollowTransform::new()));
    }
}
