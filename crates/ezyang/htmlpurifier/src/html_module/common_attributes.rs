//! `HTMLPurifier_HTMLModule_CommonAttributes`

use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_CommonAttributes`
pub struct CommonAttributes {
    base: HTMLModuleBase,
}

impl CommonAttributes {
    /// `new HTMLPurifier_HTMLModule_CommonAttributes()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("CommonAttributes");
        let mut core = PArray::new();
        core.set(0i64, AttrSpec::Includes(vec!["Style".into()]));
        for (k, v) in attrs(&[("class", "Class"), ("id", "ID"), ("title", "CDATA"), ("contenteditable", "ContentEditable")]).iter() {
            core.set(k.clone(), v.clone());
        }
        base.attr_collections.set("Core", core);
        base.attr_collections.set("Lang", PArray::new());
        let mut i18n = PArray::new();
        i18n.set(0i64, AttrSpec::Includes(vec!["Lang".into()])); // proprietary, for xml:lang/lang
        base.attr_collections.set("I18N", i18n);
        let mut common = PArray::new();
        common.set(0i64, AttrSpec::Includes(vec!["Core".into(), "I18N".into()]));
        base.attr_collections.set("Common", common);
        CommonAttributes { base }
    }
}

impl Default for CommonAttributes {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for CommonAttributes {
    crate::html_module_common!();
}
