//! `HTMLPurifier_HTMLModule_Tidy_Strict`

use std::rc::Rc;

use crate::child_def::required::Elements;
use crate::child_def::strict_blockquote::StrictBlockquote;
use crate::child_def::ChildDefRef;
use crate::config::Config;
use crate::element_def::ElementDef;
use crate::html_module::tidy::xhtml_and_html4::XHTMLAndHTML4;
use crate::html_module::tidy::{Fix, Tidy};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Tidy_Strict` (extends Tidy_XHTMLAndHTML4)
pub struct Strict {
    tidy: Tidy,
}

impl Strict {
    /// `new HTMLPurifier_HTMLModule_Tidy_Strict()`
    pub fn new() -> Self {
        let mut tidy = Tidy::with("Tidy_Strict", "light");
        tidy.base.defines_child_def = true;
        Strict { tidy }
    }

    /// `makeFixes()`
    pub fn make_fixes(&self) -> PArray<Fix> {
        let mut r = XHTMLAndHTML4::make_fixes();
        r.set("blockquote#content_model_type", Fix::Str("strictblockquote".into()));
        r
    }
}

impl Default for Strict {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Strict {
    fn base(&self) -> &HTMLModuleBase {
        &self.tidy.base
    }
    fn base_mut(&mut self) -> &mut HTMLModuleBase {
        &mut self.tidy.base
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn setup(&mut self, config: &Config) {
        let fixes = self.make_fixes();
        self.tidy.setup_fixes(config, fixes);
    }
    fn get_child_def(&self, def: &ElementDef) -> Option<ChildDefRef> {
        if def.content_model_type.as_deref() != Some("strictblockquote") {
            return None; // parent::getChildDef($def)
        }
        Some(Rc::new(StrictBlockquote::new(Elements::Str(def.content_model.clone().unwrap_or_default()))))
    }
}
