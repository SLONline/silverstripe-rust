//! `HTMLPurifier_HTMLModule_XMLCommonAttributes`

use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_XMLCommonAttributes`
pub struct XMLCommonAttributes {
    base: HTMLModuleBase,
}

impl XMLCommonAttributes {
    /// `new HTMLPurifier_HTMLModule_XMLCommonAttributes()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("XMLCommonAttributes");
        base.attr_collections.set("Lang", attrs(&[("xml:lang", "LanguageCode")]));
        XMLCommonAttributes { base }
    }
}

impl Default for XMLCommonAttributes {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for XMLCommonAttributes {
    crate::html_module_common!();
}
