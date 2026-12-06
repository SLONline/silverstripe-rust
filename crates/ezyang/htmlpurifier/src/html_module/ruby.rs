//! `HTMLPurifier_HTMLModule_Ruby`: XHTML 1.1 Ruby Annotation Module, defines elements that indicate
//! short runs of text alongside base text for annotation or pronounciation.

use crate::config::Config;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Ruby`
pub struct Ruby {
    base: HTMLModuleBase,
}

impl Ruby {
    /// `new HTMLPurifier_HTMLModule_Ruby()`
    pub fn new() -> Self {
        Ruby { base: HTMLModuleBase::named("Ruby") }
    }
}

impl Default for Ruby {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Ruby {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let b = &mut self.base;
        b.add_element("ruby", Some("Inline"), "Custom: ((rb, (rt | (rp, rt, rp))) | (rbc, rtc, rtc?))".into(), &["Common"], PArray::new());
        b.add_element("rbc", None, "Required: rb".into(), &["Common"], PArray::new());
        b.add_element("rtc", None, "Required: rt".into(), &["Common"], PArray::new());
        let rb = b.add_element("rb", None, "Inline".into(), &["Common"], PArray::new());
        rb.excludes = PArray::lookup(["ruby"]);
        let rt = b.add_element("rt", None, "Inline".into(), &["Common"], attrs(&[("rbspan", "Number")]));
        rt.excludes = PArray::lookup(["ruby"]);
        b.add_element("rp", None, "Optional: #PCDATA".into(), &["Common"], PArray::new());
    }
}
