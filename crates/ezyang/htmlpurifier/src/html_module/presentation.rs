//! `HTMLPurifier_HTMLModule_Presentation`: XHTML 1.1 Presentation Module, defines simple presentation-
//! related markup. Text Extension Module.
//!
//! Note: the 'Inline' content set is actually 'Flow' with some exceptions: see the spec.

use crate::config::Config;
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Presentation`
pub struct Presentation {
    base: HTMLModuleBase,
}

impl Presentation {
    /// `new HTMLPurifier_HTMLModule_Presentation()`
    pub fn new() -> Self {
        Presentation { base: HTMLModuleBase::named("Presentation") }
    }
}

impl Default for Presentation {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Presentation {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let b = &mut self.base;
        b.add_element("hr", Some("Block"), "Empty".into(), &["Common"], PArray::new());
        b.add_element("sub", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("sup", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        for name in ["b", "big", "i", "small", "tt"] {
            let e = b.add_element(name, Some("Inline"), "Inline".into(), &["Common"], PArray::new());
            e.formatting = Some(true);
        }
    }
}
