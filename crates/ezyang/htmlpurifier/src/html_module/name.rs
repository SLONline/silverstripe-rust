//! `HTMLPurifier_HTMLModule_Name`

use std::rc::Rc;

use crate::attr_transform::name_sync::NameSync;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Name`
pub struct Name {
    base: HTMLModuleBase,
}

impl Name {
    /// `new HTMLPurifier_HTMLModule_Name()`
    pub fn new() -> Self {
        Name { base: HTMLModuleBase::named("Name") }
    }
}

impl Default for Name {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Name {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        let elements = ["a", "applet", "form", "frame", "iframe", "img", "map"];
        for name in elements {
            let use_cdata = config.get_bool("HTML.Attr.Name.UseCDATA");
            let element = self.base.add_blank_element(name);
            element.attr.set("name", AttrSpec::t("CDATA"));
            if !use_cdata {
                element.attr_transform_post.push(Rc::new(NameSync::new()));
            }
        }
    }
}
