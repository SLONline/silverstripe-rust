//! `HTMLPurifier_HTMLModule_SafeEmbed`: a "safe" embed module. See SafeObject. This is a proprietary
//! element.

use std::rc::Rc;

use crate::attr_transform::safe_embed::SafeEmbed as SafeEmbedTransform;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};

/// `HTMLPurifier_HTMLModule_SafeEmbed`
pub struct SafeEmbed {
    base: HTMLModuleBase,
}

impl SafeEmbed {
    /// `new HTMLPurifier_HTMLModule_SafeEmbed()`
    pub fn new() -> Self {
        SafeEmbed { base: HTMLModuleBase::named("SafeEmbed") }
    }
}

impl Default for SafeEmbed {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for SafeEmbed {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        let max = config.get("HTML.MaxImgLength").to_php_string();
        let mut a = attrs(&[("src*", "URI#embedded"), ("type", "Enum#application/x-shockwave-flash")]);
        a.set("width", AttrSpec::Type(format!("Pixels#{max}")));
        a.set("height", AttrSpec::Type(format!("Pixels#{max}")));
        for (k, v) in [
            ("allowscriptaccess", "Enum#never"),
            ("allownetworking", "Enum#internal"),
            ("flashvars", "Text"),
            ("wmode", "Enum#window,transparent,opaque"),
            ("name", "ID"),
        ] {
            a.set(k, AttrSpec::t(v));
        }
        let embed = self.base.add_element("embed", Some("Inline"), "Empty".into(), &["Common"], a);
        embed.attr_transform_post.push(Rc::new(SafeEmbedTransform));
    }
}
