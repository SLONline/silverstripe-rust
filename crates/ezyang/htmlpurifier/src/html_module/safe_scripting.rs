//! `HTMLPurifier_HTMLModule_SafeScripting`: a "safe" script module. No inline JS is allowed, and
//! pointed to JS files must match whitelist.

use std::rc::Rc;

use crate::attr_def::r#enum::Enum;
use crate::attr_transform::script_required::ScriptRequired;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_SafeScripting`
pub struct SafeScripting {
    base: HTMLModuleBase,
}

impl SafeScripting {
    /// `new HTMLPurifier_HTMLModule_SafeScripting()`
    pub fn new() -> Self {
        SafeScripting { base: HTMLModuleBase::named("SafeScripting") }
    }
}

impl Default for SafeScripting {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for SafeScripting {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        // These definitions are not intrinsically safe: the attribute transforms are a vital part of
        // ensuring safety.
        let allowed = config.get_lookup("HTML.SafeScripting");
        let mut a = attrs(&[("type", "Enum#text/javascript")]);
        a.set(
            "src*",
            AttrSpec::Def(Rc::new(Enum::new(allowed.keys().map(|k| k.as_string()).collect::<Vec<_>>(), /*case sensitive*/ true))),
        );
        let script = self.base.add_element(
            "script",
            Some("Inline"),
            "Optional:".into(), // Not `Empty` to not allow to autoclose the <script /> tag @see https://www.w3.org/TR/html4/interact/scripts.html
            &[],
            a,
        );
        let t: AttrTransformRef = Rc::new(ScriptRequired);
        script.attr_transform_post.push(t.clone());
        script.attr_transform_pre.push(t);
    }
}
