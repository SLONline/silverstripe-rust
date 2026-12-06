//! `HTMLPurifier_HTMLModule_NonXMLCommonAttributes`

use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_NonXMLCommonAttributes`
pub struct NonXMLCommonAttributes {
    base: HTMLModuleBase,
}

impl NonXMLCommonAttributes {
    /// `new HTMLPurifier_HTMLModule_NonXMLCommonAttributes()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("NonXMLCommonAttributes");
        base.attr_collections.set("Lang", attrs(&[("lang", "LanguageCode")]));
        NonXMLCommonAttributes { base }
    }
}

impl Default for NonXMLCommonAttributes {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for NonXMLCommonAttributes {
    crate::html_module_common!();
}
