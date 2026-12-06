//! `HTMLPurifier_HTMLModule_Iframe`: XHTML 1.1 Iframe Module provides inline frames.
//!
//! This module is not considered safe unless an Iframe whitelisting mechanism is specified. Currently,
//! the only such mechanism is %URL.SafeIframeRegexp

use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_Iframe`
pub struct Iframe {
    base: HTMLModuleBase,
}

impl Iframe {
    /// `new HTMLPurifier_HTMLModule_Iframe()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Iframe");
        base.safe = false;
        Iframe { base }
    }
}

impl Default for Iframe {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Iframe {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        if config.get_bool("HTML.SafeIframe") {
            self.base.safe = true;
        }
        let mut attrs = attrs(&[
            ("src", "URI#embedded"),
            ("width", "Length"),
            ("height", "Length"),
            ("name", "ID"),
            ("scrolling", "Enum#yes,no,auto"),
            ("frameborder", "Enum#0,1"),
            ("longdesc", "URI"),
            ("marginheight", "Pixels"),
            ("marginwidth", "Pixels"),
        ]);
        if config.get_bool("HTML.Trusted") {
            attrs.set("allowfullscreen", AttrSpec::t("Bool#allowfullscreen"));
        }
        self.base.add_element("iframe", Some("Inline"), "Flow".into(), &["Common"], attrs);
    }
}
