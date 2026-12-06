//! `HTMLPurifier_HTMLModule_SafeObject`: a "safe" object module. In theory, objects permitted by this
//! module will be safe, and untrusted users can be allowed to embed arbitrary flash objects (maybe
//! other types too, but only Flash is supported as of right now). Highly experimental.

use std::rc::Rc;

use crate::attr_def::r#enum::Enum;
use crate::attr_transform::safe_object::SafeObject as SafeObjectTransform;
use crate::attr_transform::safe_param::SafeParam;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase, InjectorSpec};

/// `HTMLPurifier_HTMLModule_SafeObject`
pub struct SafeObject {
    base: HTMLModuleBase,
}

impl SafeObject {
    /// `new HTMLPurifier_HTMLModule_SafeObject()`
    pub fn new() -> Self {
        SafeObject { base: HTMLModuleBase::named("SafeObject") }
    }
}

impl Default for SafeObject {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for SafeObject {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        // These definitions are not intrinsically safe: the attribute transforms are a vital part of
        // ensuring safety.
        let max = config.get("HTML.MaxImgLength").to_php_string();
        let mut a = attrs(&[
            // While technically not required by the spec, we're forcing it to this value.
            ("type", "Enum#application/x-shockwave-flash"),
        ]);
        a.set("width", AttrSpec::Type(format!("Pixels#{max}")));
        a.set("height", AttrSpec::Type(format!("Pixels#{max}")));
        a.set("data", AttrSpec::t("URI#embedded"));
        a.set(
            "codebase",
            AttrSpec::Def(Rc::new(Enum::new(
                ["http://download.macromedia.com/pub/shockwave/cabs/flash/swflash.cab#version=6,0,40,0"],
                false,
            ))),
        );
        let object = self.base.add_element("object", Some("Inline"), "Optional: param | Flow | #PCDATA".into(), &["Common"], a);
        object.attr_transform_post.push(Rc::new(SafeObjectTransform));
        let param = self.base.add_element(
            "param",
            None,
            "Empty".into(),
            &[],
            attrs(&[("id", "ID"), ("name*", "Text"), ("value", "Text")]),
        );
        param.attr_transform_post.push(Rc::new(SafeParam::new()));
        self.base.info_injector.push(InjectorSpec::Name("SafeObject".into()));
    }
}
