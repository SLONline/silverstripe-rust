//! `HTMLPurifier_HTMLModule_Object`: XHTML 1.1 Object Module, defines elements for generic object
//! inclusion
//!
//! Warning: Users will commonly use <embed> to cater to legacy browsers: this module does not allow
//! this sort of behavior

use crate::config::Config;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Object`
pub struct Object {
    base: HTMLModuleBase,
}

impl Object {
    /// `new HTMLPurifier_HTMLModule_Object()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Object");
        base.safe = false;
        Object { base }
    }
}

impl Default for Object {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Object {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        self.base.add_element(
            "object",
            Some("Inline"),
            "Optional: #PCDATA | Flow | param".into(),
            &["Common"],
            attrs(&[
                ("archive", "URI"),
                ("classid", "URI"),
                ("codebase", "URI"),
                ("codetype", "Text"),
                ("data", "URI"),
                ("declare", "Bool#declare"),
                ("height", "Length"),
                ("name", "CDATA"),
                ("standby", "Text"),
                ("tabindex", "Number"),
                ("type", "ContentType"),
                ("width", "Length"),
            ]),
        );
        self.base.add_element(
            "param",
            None,
            "Empty".into(),
            &[],
            attrs(&[
                ("id", "ID"),
                ("name*", "Text"),
                ("type", "Text"),
                ("value", "Text"),
                ("valuetype", "Enum#data,ref,object"),
            ]),
        );
    }
}
