//! `HTMLPurifier_HTMLModule_Tidy_Name`: name is deprecated, but allowed in strict doctypes, so ony
//! IDs need to be set.

use std::rc::Rc;

use crate::attr_transform::name::Name as NameTransform;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::html_module::tidy::{Fix, Tidy};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Tidy_Name`
pub struct Name {
    tidy: Tidy,
}

impl Name {
    /// `new HTMLPurifier_HTMLModule_Tidy_Name()`
    pub fn new() -> Self {
        Name { tidy: Tidy::with("Tidy_Name", "heavy") }
    }

    /// `makeFixes()`
    pub fn make_fixes(&self) -> PArray<Fix> {
        let mut r = PArray::new();
        // @name for img, a -----------------------------------------------
        // Technically, it's allowed even on strict, so we allow authors to use it. However, it might
        // not be desirable to have this attribute in one's document.
        let t: AttrTransformRef = Rc::new(NameTransform);
        r.set("img@name", Fix::Attr(t.clone()));
        r.set("a@name", Fix::Attr(t));
        r
    }
}

impl Default for Name {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Name {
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
