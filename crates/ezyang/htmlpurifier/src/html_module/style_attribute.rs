//! `HTMLPurifier_HTMLModule_StyleAttribute`: XHTML 1.1 Edit Module, defines editing-related elements.
//! Text Extension Module.

use std::rc::Rc;

use crate::attr_def::css::CSS;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_StyleAttribute`
pub struct StyleAttribute {
    base: HTMLModuleBase,
}

impl StyleAttribute {
    /// `new HTMLPurifier_HTMLModule_StyleAttribute()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("StyleAttribute");
        let mut style = PArray::new();
        style.set("style", AttrSpec::False); // see constructor
        base.attr_collections.set("Style", style);
        let mut core = PArray::new();
        core.set(0i64, AttrSpec::Includes(vec!["Style".into()]));
        base.attr_collections.set("Core", core);
        StyleAttribute { base }
    }
}

impl Default for StyleAttribute {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for StyleAttribute {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        self.base.attr_collections.get_mut(&"Style".into()).unwrap().set("style", AttrSpec::Def(Rc::new(CSS::new())));
    }
}
