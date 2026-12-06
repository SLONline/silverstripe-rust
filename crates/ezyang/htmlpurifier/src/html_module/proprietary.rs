//! `HTMLPurifier_HTMLModule_Proprietary`: module defines proprietary tags and attributes in HTML.
//!
//! Warning: If this module is enabled, standards-compliance is off!

use crate::config::Config;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Proprietary`
pub struct Proprietary {
    base: HTMLModuleBase,
}

impl Proprietary {
    /// `new HTMLPurifier_HTMLModule_Proprietary()`
    pub fn new() -> Self {
        Proprietary { base: HTMLModuleBase::named("Proprietary") }
    }
}

impl Default for Proprietary {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Proprietary {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        self.base.add_element(
            "marquee",
            Some("Inline"),
            "Flow".into(),
            &["Common"],
            attrs(&[
                ("direction", "Enum#left,right,up,down"),
                ("behavior", "Enum#alternate"),
                ("width", "Length"),
                ("height", "Length"),
                ("scrolldelay", "Number"),
                ("scrollamount", "Number"),
                ("loop", "Number"),
                ("bgcolor", "Color"),
                ("hspace", "Pixels"),
                ("vspace", "Pixels"),
            ]),
        );
    }
}
