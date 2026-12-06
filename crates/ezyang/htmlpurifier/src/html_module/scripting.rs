//! `HTMLPurifier_HTMLModule_Scripting`: XHTML 1.1 Scripting module, defines elements that are used to
//! contain information pertaining to executable scripts or the lack of support for executable scripts.
//!
//! Note: this module does not contain inline scripting elements

use std::rc::Rc;

use crate::attr_def::r#enum::Enum;
use crate::attr_def::uri::URI;
use crate::attr_transform::script_required::ScriptRequired;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::element_def::{AttrSpec, ElementDef};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Scripting`
pub struct Scripting {
    base: HTMLModuleBase,
}

impl Scripting {
    /// `new HTMLPurifier_HTMLModule_Scripting()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Scripting");
        base.elements = vec!["script".into(), "noscript".into()];
        base.content_sets.set("Block", "script | noscript".to_string());
        base.content_sets.set("Inline", "script | noscript".to_string());
        base.safe = false;
        Scripting { base }
    }
}

impl Default for Scripting {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Scripting {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        // TODO: create custom child-definition for noscript that auto-wraps stray #PCDATA in
        // in-line, but will be a bit more work (when the child def is implemented).

        // In theory, this could be safe, but I don't see any reason to allow it.
        let mut noscript = ElementDef::default();
        noscript.attr.set(0i64, AttrSpec::Includes(vec!["Common".into()]));
        noscript.content_model = Some("Heading | List | Block".into());
        noscript.content_model_type = Some("required".into());
        self.base.info.set("noscript", noscript);

        let mut script = ElementDef::default();
        let mut attr = PArray::new();
        attr.set("defer", AttrSpec::Def(Rc::new(Enum::new(["defer"], false))));
        attr.set("src", AttrSpec::Def(Rc::new(URI::new(true))));
        attr.set("type", AttrSpec::Def(Rc::new(Enum::new(["text/javascript"], false))));
        script.attr = attr;
        script.content_model = Some("#PCDATA".into());
        script.content_model_type = Some("optional".into());
        let t: AttrTransformRef = Rc::new(ScriptRequired);
        script.attr_transform_post.push(t.clone());
        script.attr_transform_pre.push(t);
        self.base.info.set("script", script);
    }
}
