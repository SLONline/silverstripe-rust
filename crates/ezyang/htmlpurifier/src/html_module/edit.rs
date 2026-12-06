//! `HTMLPurifier_HTMLModule_Edit`: XHTML 1.1 Edit Module, defines editing-related elements. Text
//! Extension Module.

use std::rc::Rc;

use crate::child_def::chameleon::Chameleon;
use crate::child_def::required::Elements;
use crate::child_def::ChildDefRef;
use crate::config::Config;
use crate::element_def::ElementDef;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Edit`
pub struct Edit {
    base: HTMLModuleBase,
}

impl Edit {
    /// `new HTMLPurifier_HTMLModule_Edit()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Edit");
        base.defines_child_def = true;
        Edit { base }
    }
}

impl Default for Edit {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Edit {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let contents = "Chameleon: #PCDATA | Inline ! #PCDATA | Flow";
        let attr = attrs(&[
            ("cite", "URI"),
            // 'datetime' => 'Datetime', // not implemented
        ]);
        self.base.add_element("del", Some("Inline"), contents.into(), &["Common"], attr.clone());
        self.base.add_element("ins", Some("Inline"), contents.into(), &["Common"], attr);
    }

    // HTML 4.01 specifies that ins/del must not contain block elements when used in an inline context,
    // chameleon is a complicated workaround to acheive this effect

    // Inline context ! Block context (exclamation mark is separator, see getChildDef for parsing)
    fn get_child_def(&self, def: &ElementDef) -> Option<ChildDefRef> {
        if def.content_model_type.as_deref() != Some("chameleon") {
            return None;
        }
        let model = def.content_model.clone().unwrap_or_default();
        let value: Vec<&str> = model.split('!').collect();
        Some(Rc::new(Chameleon::new(
            Elements::Str(value[0].to_string()),
            Elements::Str(value.get(1).copied().unwrap_or("").to_string()),
        )))
    }
}
