//! `HTMLPurifier_HTMLModule_Tidy_XHTMLAndHTML4`

use std::rc::Rc;

use crate::attr_transform::bg_color::BgColor;
use crate::attr_transform::bool_to_css::BoolToCSS;
use crate::attr_transform::border::Border;
use crate::attr_transform::enum_to_css::EnumToCSS;
use crate::attr_transform::img_space::ImgSpace;
use crate::attr_transform::length::Length;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::html_module::tidy::{Fix, Tidy};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;
use crate::tag_transform::font::Font;
use crate::tag_transform::simple::Simple;

/// `HTMLPurifier_HTMLModule_Tidy_XHTMLAndHTML4`
pub struct XHTMLAndHTML4 {
    tidy: Tidy,
}

/// `$r['a'] = $r['b'] = ... = $x;`: PHP assigns the innermost (last) key first
fn chain(r: &mut PArray<Fix>, keys: &[&str], t: AttrTransformRef) {
    for k in keys.iter().rev() {
        r.set(*k, Fix::Attr(t.clone()));
    }
}

impl XHTMLAndHTML4 {
    /// `new HTMLPurifier_HTMLModule_Tidy_XHTMLAndHTML4()`
    pub fn new() -> Self {
        XHTMLAndHTML4 { tidy: Tidy::new() }
    }

    /// `makeFixes()`
    pub fn make_fixes() -> PArray<Fix> {
        let mut r = PArray::new();

        // == deprecated tag transforms ===================================

        r.set("font", Fix::Tag(Rc::new(Font)));
        r.set("menu", Fix::Tag(Rc::new(Simple::new("ul", None))));
        r.set("dir", Fix::Tag(Rc::new(Simple::new("ul", None))));
        r.set("center", Fix::Tag(Rc::new(Simple::new("div", Some("text-align:center;")))));
        r.set("u", Fix::Tag(Rc::new(Simple::new("span", Some("text-decoration:underline;")))));
        r.set("s", Fix::Tag(Rc::new(Simple::new("span", Some("text-decoration:line-through;")))));
        r.set("strike", Fix::Tag(Rc::new(Simple::new("span", Some("text-decoration:line-through;")))));

        // == deprecated attribute transforms =============================

        r.set(
            "caption@align",
            Fix::Attr(Rc::new(EnumToCSS::new(
                "align",
                &[
                    // we're following IE's behavior, not Firefox's, due to the fact that no one
                    // supports caption-side:right, W3C included (with CSS 2.1). This is a slightly
                    // unreasonable attribute!
                    ("left", "text-align:left;"),
                    ("right", "text-align:right;"),
                    ("top", "caption-side:top;"),
                    ("bottom", "caption-side:bottom;"), // not supported by IE
                ],
                false,
            ))),
        );

        // @align for img -------------------------------------------------
        r.set(
            "img@align",
            Fix::Attr(Rc::new(EnumToCSS::new(
                "align",
                &[
                    ("left", "float:left;"),
                    ("right", "float:right;"),
                    ("top", "vertical-align:top;"),
                    ("middle", "vertical-align:middle;"),
                    ("bottom", "vertical-align:baseline;"),
                ],
                false,
            ))),
        );

        // @align for table -----------------------------------------------
        r.set(
            "table@align",
            Fix::Attr(Rc::new(EnumToCSS::new(
                "align",
                &[
                    ("left", "float:left;"),
                    ("center", "margin-left:auto;margin-right:auto;"),
                    ("right", "float:right;"),
                ],
                false,
            ))),
        );

        // @align for hr -----------------------------------------------
        r.set(
            "hr@align",
            Fix::Attr(Rc::new(EnumToCSS::new(
                "align",
                &[
                    // we use both text-align and margin because these work for different browsers
                    // (IE and Firefox, respectively) and the melange makes for a pretty cross-compatible
                    // solution
                    ("left", "margin-left:0;margin-right:auto;text-align:left;"),
                    ("center", "margin-left:auto;margin-right:auto;text-align:center;"),
                    ("right", "margin-left:auto;margin-right:0;text-align:right;"),
                ],
                false,
            ))),
        );

        // @align for h1, h2, h3, h4, h5, h6, p, div ----------------------
        // {{{
        let align_values = ["left", "right", "center", "justify"];
        let align_lookup: Vec<(String, String)> = align_values.iter().map(|v| (v.to_string(), format!("text-align:{v};"))).collect();
        let align_lookup: Vec<(&str, &str)> = align_lookup.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        // }}}
        chain(
            &mut r,
            &["h1@align", "h2@align", "h3@align", "h4@align", "h5@align", "h6@align", "p@align", "div@align"],
            Rc::new(EnumToCSS::new("align", &align_lookup, false)),
        );

        // @bgcolor for table, tr, td, th ---------------------------------
        chain(&mut r, &["table@bgcolor", "tr@bgcolor", "td@bgcolor", "th@bgcolor"], Rc::new(BgColor));

        // @border for img ------------------------------------------------
        r.set("img@border", Fix::Attr(Rc::new(Border)));

        // @clear for br --------------------------------------------------
        r.set(
            "br@clear",
            Fix::Attr(Rc::new(EnumToCSS::new(
                "clear",
                &[("left", "clear:left;"), ("right", "clear:right;"), ("all", "clear:both;"), ("none", "clear:none;")],
                false,
            ))),
        );

        // @height for td, th ---------------------------------------------
        chain(&mut r, &["td@height", "th@height"], Rc::new(Length::new("height", None)));

        // @hspace for img ------------------------------------------------
        r.set("img@hspace", Fix::Attr(Rc::new(ImgSpace::new("hspace"))));

        // @noshade for hr ------------------------------------------------
        // this transformation is not precise but often good enough. different browsers use different
        // styles to designate noshade
        r.set(
            "hr@noshade",
            Fix::Attr(Rc::new(BoolToCSS::new("noshade", "color:#808080;background-color:#808080;border:0;"))),
        );

        // @nowrap for td, th ---------------------------------------------
        chain(&mut r, &["td@nowrap", "th@nowrap"], Rc::new(BoolToCSS::new("nowrap", "white-space:nowrap;")));

        // @size for hr  --------------------------------------------------
        r.set("hr@size", Fix::Attr(Rc::new(Length::new("size", Some("height")))));

        // @type for li, ol, ul -------------------------------------------
        // {{{
        let ul_types = [
            ("disc", "list-style-type:disc;"),
            ("square", "list-style-type:square;"),
            ("circle", "list-style-type:circle;"),
        ];
        let ol_types = [
            ("1", "list-style-type:decimal;"),
            ("i", "list-style-type:lower-roman;"),
            ("I", "list-style-type:upper-roman;"),
            ("a", "list-style-type:lower-alpha;"),
            ("A", "list-style-type:upper-alpha;"),
        ];
        let li_types: Vec<(&str, &str)> = ul_types.iter().chain(ol_types.iter()).copied().collect();
        // }}}

        r.set("ul@type", Fix::Attr(Rc::new(EnumToCSS::new("type", &ul_types, false))));
        r.set("ol@type", Fix::Attr(Rc::new(EnumToCSS::new("type", &ol_types, true))));
        r.set("li@type", Fix::Attr(Rc::new(EnumToCSS::new("type", &li_types, true))));

        // @vspace for img ------------------------------------------------
        r.set("img@vspace", Fix::Attr(Rc::new(ImgSpace::new("vspace"))));

        // @width for table, hr, td, th, col ------------------------------------------
        chain(&mut r, &["table@width", "td@width", "th@width", "col@width", "hr@width"], Rc::new(Length::new("width", None)));

        r
    }
}

impl Default for XHTMLAndHTML4 {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for XHTMLAndHTML4 {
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
        self.tidy.setup_fixes(config, Self::make_fixes());
    }
}
