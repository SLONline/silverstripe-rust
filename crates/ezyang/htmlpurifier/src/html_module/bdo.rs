//! `HTMLPurifier_HTMLModule_Bdo`: XHTML 1.1 Bi-directional Text Module, defines elements that declare
//! directionality of content. Text Extension Module.

use std::rc::Rc;

use crate::attr_transform::bdo_dir::BdoDir;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Bdo`
pub struct Bdo {
    base: HTMLModuleBase,
}

impl Bdo {
    /// `new HTMLPurifier_HTMLModule_Bdo()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Bdo");
        let mut i18n = PArray::new();
        i18n.set("dir", AttrSpec::False);
        base.attr_collections.set("I18N", i18n);
        Bdo { base }
    }
}

impl Default for Bdo {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Bdo {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let bdo = self.base.add_element(
            "bdo",
            Some("Inline"),
            "Inline".into(),
            &["Core", "Lang"],
            attrs(&[
                ("dir", "Enum#ltr,rtl"), // required
                // The Abstract Module specification has the attribute inclusions set to Common, but this
                // is not properly correct.
            ]),
        );
        bdo.attr_transform_post.push(Rc::new(BdoDir));
        self.base.attr_collections.get_mut(&"I18N".into()).unwrap().set("dir", AttrSpec::t("Enum#ltr,rtl"));
    }
}
