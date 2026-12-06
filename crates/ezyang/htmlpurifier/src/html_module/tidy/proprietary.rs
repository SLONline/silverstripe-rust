//! `HTMLPurifier_HTMLModule_Tidy_Proprietary`

use std::rc::Rc;

use crate::attr_transform::background::Background;
use crate::attr_transform::length::Length;
use crate::config::Config;
use crate::html_module::tidy::{Fix, Tidy};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Tidy_Proprietary`
pub struct Proprietary {
    tidy: Tidy,
}

impl Proprietary {
    /// `new HTMLPurifier_HTMLModule_Tidy_Proprietary()`
    pub fn new() -> Self {
        Proprietary { tidy: Tidy::with("Tidy_Proprietary", "light") }
    }

    /// `makeFixes()`
    pub fn make_fixes(&self) -> PArray<Fix> {
        let mut r = PArray::new();
        // Brought in for :background, but every element gets its own object as in PHP
        for e in ["table", "td", "th", "tr", "thead", "tfoot", "tbody"] {
            r.set(format!("{e}@background"), Fix::Attr(Rc::new(Background)));
        }
        r.set("table@height", Fix::Attr(Rc::new(Length::new("height", None))));
        r
    }
}

impl Default for Proprietary {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Proprietary {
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
