//! `HTMLPurifier_HTMLModule_Tidy_XHTML`

use std::rc::Rc;

use crate::attr_transform::lang::Lang;
use crate::config::Config;
use crate::html_module::tidy::{Fix, Tidy};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Tidy_XHTML`
pub struct XHTML {
    tidy: Tidy,
}

impl XHTML {
    /// `new HTMLPurifier_HTMLModule_Tidy_XHTML()`
    pub fn new() -> Self {
        XHTML { tidy: Tidy::with("Tidy_XHTML", "medium") }
    }

    /// `makeFixes()`
    pub fn make_fixes(&self) -> PArray<Fix> {
        let mut r = PArray::new();
        r.set("@lang", Fix::Attr(Rc::new(Lang)));
        r
    }
}

impl Default for XHTML {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for XHTML {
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
}
