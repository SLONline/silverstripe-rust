//! `HTMLPurifier_HTMLModule_Legacy`: XHTML 1.1 Legacy module defines elements that were previously
//! deprecated.
//!
//! Note: Not all legacy elements have been implemented yet, which is a bit of a reverse problem as
//! compared to browsers! In addition, this legacy module may implement a bit more forms than the XHTML
//! 1.1 spec requires.

use std::rc::Rc;

use crate::attr_def::integer::Integer;
use crate::config::Config;
use crate::element_def::{AttrSpec, ChildSlot};
use crate::html_module::{attrs, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Legacy`
pub struct Legacy {
    base: HTMLModuleBase,
}

impl Legacy {
    /// `new HTMLPurifier_HTMLModule_Legacy()`
    pub fn new() -> Self {
        Legacy { base: HTMLModuleBase::named("Legacy") }
    }
}

impl Default for Legacy {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Legacy {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let b = &mut self.base;
        b.add_element(
            "basefont",
            Some("Inline"),
            "Empty".into(),
            &[],
            attrs(&[
                ("color", "Color"),
                ("face", "Text"), // extremely broad, we should
                ("size", "Text"), // tighten it
                ("id", "ID"),
            ]),
        );
        b.add_element("center", Some("Block"), "Flow".into(), &["Common"], PArray::new());
        b.add_element("dir", Some("Block"), "Required: li".into(), &["Common"], attrs(&[("compact", "Bool#compact")]));
        b.add_element(
            "font",
            Some("Inline"),
            "Inline".into(),
            &["Core", "I18N"],
            attrs(&[
                ("color", "Color"),
                ("face", "Text"), // extremely broad, we should
                ("size", "Text"), // tighten it
            ]),
        );
        b.add_element("menu", Some("Block"), "Required: li".into(), &["Common"], attrs(&[("compact", "Bool#compact")]));
        let s = b.add_element("s", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        s.formatting = Some(true);
        let strike = b.add_element("strike", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        strike.formatting = Some(true);
        let u = b.add_element("u", Some("Inline"), "Inline".into(), &["Common"], PArray::new());
        u.formatting = Some(true);

        // setup modifications to old elements

        let align = "Enum#left,right,center,justify";

        let address = b.add_blank_element("address");
        address.content_model = Some("Inline | #PCDATA | p".into());
        address.content_model_type = Some("optional".into());
        address.child = ChildSlot::False;

        let blockquote = b.add_blank_element("blockquote");
        blockquote.content_model = Some("Flow | #PCDATA".into());
        blockquote.content_model_type = Some("optional".into());
        blockquote.child = ChildSlot::False;

        let br = b.add_blank_element("br");
        br.attr.set("clear", AttrSpec::t("Enum#left,all,right,none"));

        let caption = b.add_blank_element("caption");
        caption.attr.set("align", AttrSpec::t("Enum#top,bottom,left,right"));

        let div = b.add_blank_element("div");
        div.attr.set("align", AttrSpec::t(align));

        let dl = b.add_blank_element("dl");
        dl.attr.set("compact", AttrSpec::t("Bool#compact"));

        for i in 1..=6 {
            let h = b.add_blank_element(&format!("h{i}"));
            h.attr.set("align", AttrSpec::t(align));
        }

        let hr = b.add_blank_element("hr");
        hr.attr.set("align", AttrSpec::t(align));
        hr.attr.set("noshade", AttrSpec::t("Bool#noshade"));
        hr.attr.set("size", AttrSpec::t("Pixels"));
        hr.attr.set("width", AttrSpec::t("Length"));

        let img = b.add_blank_element("img");
        img.attr.set("align", AttrSpec::t("IAlign"));
        img.attr.set("border", AttrSpec::t("Pixels"));
        img.attr.set("hspace", AttrSpec::t("Pixels"));
        img.attr.set("vspace", AttrSpec::t("Pixels"));

        // figure out this integer business

        let li = b.add_blank_element("li");
        li.attr.set("value", AttrSpec::Def(Rc::new(Integer::new(true, true, true))));
        li.attr.set("type", AttrSpec::t("Enum#s:1,i,I,a,A,disc,square,circle"));

        let ol = b.add_blank_element("ol");
        ol.attr.set("compact", AttrSpec::t("Bool#compact"));
        ol.attr.set("start", AttrSpec::Def(Rc::new(Integer::new(true, true, true))));
        ol.attr.set("type", AttrSpec::t("Enum#s:1,i,I,a,A"));

        let p = b.add_blank_element("p");
        p.attr.set("align", AttrSpec::t(align));

        let pre = b.add_blank_element("pre");
        pre.attr.set("width", AttrSpec::t("Number"));

        // script omitted

        let table = b.add_blank_element("table");
        table.attr.set("align", AttrSpec::t("Enum#left,center,right"));
        table.attr.set("bgcolor", AttrSpec::t("Color"));

        let tr = b.add_blank_element("tr");
        tr.attr.set("bgcolor", AttrSpec::t("Color"));

        let th = b.add_blank_element("th");
        th.attr.set("bgcolor", AttrSpec::t("Color"));
        th.attr.set("height", AttrSpec::t("Length"));
        th.attr.set("nowrap", AttrSpec::t("Bool#nowrap"));
        th.attr.set("width", AttrSpec::t("Length"));

        let td = b.add_blank_element("td");
        td.attr.set("bgcolor", AttrSpec::t("Color"));
        td.attr.set("height", AttrSpec::t("Length"));
        td.attr.set("nowrap", AttrSpec::t("Bool#nowrap"));
        td.attr.set("width", AttrSpec::t("Length"));

        let ul = b.add_blank_element("ul");
        ul.attr.set("compact", AttrSpec::t("Bool#compact"));
        ul.attr.set("type", AttrSpec::t("Enum#square,disc,circle"));

        // "safe" modifications to "unsafe" elements
        // WARNING: If you want to add support for an unsafe, legacy attribute, make a new TrustedLegacy
        // module with the trusted bit set appropriately

        let form = b.add_blank_element("form");
        form.content_model = Some("Flow | #PCDATA".into());
        form.content_model_type = Some("optional".into());
        form.attr.set("target", AttrSpec::t("FrameTarget"));

        let input = b.add_blank_element("input");
        input.attr.set("align", AttrSpec::t("IAlign"));

        let legend = b.add_blank_element("legend");
        legend.attr.set("align", AttrSpec::t("LAlign"));
    }
}
