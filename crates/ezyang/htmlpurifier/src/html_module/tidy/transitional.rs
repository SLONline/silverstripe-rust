//! `HTMLPurifier_HTMLModule_Tidy_Transitional`

use crate::config::Config;
use crate::html_module::tidy::xhtml_and_html4::XHTMLAndHTML4;
use crate::html_module::tidy::Tidy;
use crate::html_module::{HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Tidy_Transitional` (extends Tidy_XHTMLAndHTML4)
pub struct Transitional {
    tidy: Tidy,
}

impl Transitional {
    /// `new HTMLPurifier_HTMLModule_Tidy_Transitional()`
    pub fn new() -> Self {
        Transitional { tidy: Tidy::with("Tidy_Transitional", "heavy") }
    }
}

impl Default for Transitional {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Transitional {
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
        self.tidy.setup_fixes(config, XHTMLAndHTML4::make_fixes());
    }
}
