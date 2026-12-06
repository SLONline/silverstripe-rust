//! `HTMLPurifier_HTMLModule_Text`: XHTML 1.1 Text Module, defines basic text containers. Core Module.
//!
//! In reality, this module also defines the "Flow" content set: the module serves as a general
//! "kitchen sink" for elements of a page, being the most primitive module.

use crate::config::Config;
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Text`
pub struct Text {
    base: HTMLModuleBase,
}

impl Text {
    /// `new HTMLPurifier_HTMLModule_Text()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("Text");
        base.content_sets.set("Flow", "Heading | Block | Inline".to_string());
        Text { base }
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Text {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let b = &mut self.base;
        // Inline Phrasal -------------------------------------------------
        b.add_element("abbr", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("acronym", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("cite", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("dfn", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("kbd", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("q", Some("Inline"), "Inline".into(), &["Common"], attrs(&[("cite", "URI")]));
        b.add_element("samp", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("var", Some("Inline"), "Inline".into(), &["Common"], PArray::new());

        let em = b.add_element("em", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        em.formatting = Some(true);

        let strong = b.add_element("strong", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        strong.formatting = Some(true);

        let code = b.add_element("code", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        code.formatting = Some(true);

        // Inline Structural ----------------------------------------------
        b.add_element("span", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("br", Some("Inline"), "Empty".into(), &["Core"], PArray::new());

        // Block Phrasal --------------------------------------------------
        b.add_element("address", Some("Block"), "Inline".into(), &["Common"], PArray::new());
        b.add_element("blockquote", Some("Block"), "Optional: Heading | Block | List".into(), &["Common"], attrs(&[("cite", "URI")]));
        let pre = b.add_element("pre", Some("Block"), "Inline".into(), &["Common"], PArray::new());
        pre.excludes = HTMLModuleBase::make_lookup(&["img", "big", "small", "object", "applet", "font", "basefont"]);
        for i in 1..=6 {
            b.add_element(&format!("h{i}"), Some("Heading"), "Inline".into(), &["Common"], PArray::new());
        }

        // Block Structural -----------------------------------------------
        let p = b.add_element("p", Some("Block"), "Inline".into(), &["Common"], PArray::new());
        // array_flip() of the list: only the keys are read (isset)
        p.autoclose = PArray::lookup(["address", "blockquote", "center", "dir", "div", "dl", "fieldset", "ol", "p", "ul"]);
        b.add_element("div", Some("Block"), "Flow".into(), &["Common"], PArray::new());
    }
}
