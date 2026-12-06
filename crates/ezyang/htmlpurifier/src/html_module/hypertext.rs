//! `HTMLPurifier_HTMLModule_Hypertext`: XHTML 1.1 Hypertext Module, defines hypertext links. Core
//! Module.

use std::rc::Rc;

use crate::attr_def::html::link_types::LinkTypes;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Hypertext`
pub struct Hypertext {
    base: HTMLModuleBase,
}

impl Hypertext {
    /// `new HTMLPurifier_HTMLModule_Hypertext()`
    pub fn new() -> Self {
        Hypertext { base: HTMLModuleBase::named("Hypertext") }
    }
}

impl Default for Hypertext {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Hypertext {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let mut attr = PArray::new();
        // 'accesskey' => 'Character',
        // 'charset' => 'Charset',
        attr.set("href", AttrSpec::t("URI"));
        // 'hreflang' => 'LanguageCode',
        attr.set("rel", AttrSpec::Def(Rc::new(LinkTypes::new("rel"))));
        attr.set("rev", AttrSpec::Def(Rc::new(LinkTypes::new("rev"))));
        // 'tabindex' => 'Number',
        // 'type' => 'ContentType',
        let a = self.base.add_element("a", Some("Inline"), "Inline".into(), &["Common"], attr);
        a.formatting = Some(true);
        a.excludes = PArray::lookup(["a"]);
    }
}
