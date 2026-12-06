//! `HTMLPurifier_CSSDefinition`: defines allowed CSS attributes and what their values are.
//!
//! See also HTMLPurifier_HTMLDefinition.

use std::rc::Rc;


use crate::attr_def::css::alpha_value::AlphaValue;
use crate::attr_def::css::background::Background;
use crate::attr_def::css::background_position::BackgroundPosition;
use crate::attr_def::css::border::Border;
use crate::attr_def::css::color::Color;
use crate::attr_def::css::composite::Composite;
use crate::attr_def::css::filter::Filter;
use crate::attr_def::css::font::Font;
use crate::attr_def::css::font_family::FontFamily;
use crate::attr_def::css::important_decorator::ImportantDecorator;
use crate::attr_def::css::length::Length;
use crate::attr_def::css::list_style::ListStyle;
use crate::attr_def::css::multiple::Multiple;
use crate::attr_def::css::number::Number;
use crate::attr_def::css::percentage::Percentage;
use crate::attr_def::css::ratio::Ratio;
use crate::attr_def::css::text_decoration::TextDecoration;
use crate::attr_def::css::uri::URI as CssURI;
use crate::attr_def::integer::Integer;
use crate::attr_def::r#enum::Enum;
use crate::attr_def::switch::Switch;
use crate::attr_def::AttrDefRef;
use crate::config::Config;
use crate::definition::{Definition, DefinitionBase};
use crate::php::{self, Level, PArray};

/// `HTMLPurifier_CSSDefinition`
#[derive(Clone)]
pub struct CSSDefinition {
    base: DefinitionBase,
    /// Assoc array of attribute name to definition object.
    pub info: PArray<AttrDefRef>,
}

fn rc<T: crate::attr_def::AttrDef>(d: T) -> AttrDefRef {
    Rc::new(d)
}

fn enum_(values: &[&str], case_sensitive: bool) -> AttrDefRef {
    rc(Enum::new(values.iter().copied(), case_sensitive))
}

fn composite(defs: Vec<AttrDefRef>) -> AttrDefRef {
    rc(Composite::new(defs))
}

impl CSSDefinition {
    fn set(&mut self, keys: &[&str], def: &AttrDefRef) {
        for k in keys {
            self.info.set(*k, def.clone());
        }
    }

    /// `doSetupProprietary()`
    fn do_setup_proprietary(&mut self, _config: &Config) {
        // Internet Explorer only scrollbar colors
        self.info.set("scrollbar-arrow-color", rc(Color::new()));
        self.info.set("scrollbar-base-color", rc(Color::new()));
        self.info.set("scrollbar-darkshadow-color", rc(Color::new()));
        self.info.set("scrollbar-face-color", rc(Color::new()));
        self.info.set("scrollbar-highlight-color", rc(Color::new()));
        self.info.set("scrollbar-shadow-color", rc(Color::new()));
        // vendor specific prefixes of opacity
        self.info.set("-moz-opacity", rc(AlphaValue::new()));
        self.info.set("-khtml-opacity", rc(AlphaValue::new()));
        // only opacity, for now
        self.info.set("filter", rc(Filter::new()));
        // more CSS3
        let page_break = enum_(&["auto", "always", "avoid", "left", "right"], false);
        self.set(&["page-break-after", "page-break-before"], &page_break);
        self.info.set("page-break-inside", enum_(&["auto", "avoid"], false));
        let border_radius = composite(vec![rc(Percentage::new(true)), rc(Length::new(Some("0"), None))]);
        let corner = rc(Multiple::new(border_radius.clone(), 2));
        self.set(
            &["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"],
            &corner,
        );
        // TODO: support SLASH syntax
        self.info.set("border-radius", rc(Multiple::new(border_radius, 4)));
    }

    /// `doSetupTricky()`
    fn do_setup_tricky(&mut self, _config: &Config) {
        self.info.set(
            "display",
            enum_(
                &[
                    "inline",
                    "block",
                    "list-item",
                    "run-in",
                    "compact",
                    "marker",
                    "table",
                    "inline-block",
                    "inline-table",
                    "table-row-group",
                    "table-header-group",
                    "table-footer-group",
                    "table-row",
                    "table-column-group",
                    "table-column",
                    "table-cell",
                    "table-caption",
                    "none",
                ],
                false,
            ),
        );
        self.info.set("visibility", enum_(&["visible", "hidden", "collapse"], false));
        self.info.set("overflow", enum_(&["visible", "hidden", "auto", "scroll"], false));
        self.info.set("opacity", rc(AlphaValue::new()));
    }

    /// `doSetupTrusted()`
    fn do_setup_trusted(&mut self, _config: &Config) {
        self.info.set("position", enum_(&["static", "relative", "absolute", "fixed"], false));
        let offset = composite(vec![rc(Length::new(None, None)), rc(Percentage::new(false)), enum_(&["auto"], false)]);
        self.set(&["top", "left", "right", "bottom"], &offset);
        self.info.set("z-index", composite(vec![rc(Integer::new(true, true, true)), enum_(&["auto"], false)]));
    }

    /// Performs extra config-based processing. Based off of HTMLPurifier_HTMLDefinition.
    fn setup_config_stuff(&mut self, config: &Config) {
        // setup allowed elements
        let support = "(for information on implementing this, see the support forums) ";
        let allowed_properties = config.get("CSS.AllowedProperties");
        if !allowed_properties.is_null() {
            let mut allowed_properties = allowed_properties.lookup();
            let names: Vec<_> = self.info.keys().cloned().collect();
            for name in names {
                if !allowed_properties.has(&name) {
                    self.info.remove(&name);
                }
                allowed_properties.remove(&name);
            }
            // emit errors
            for (name, _) in allowed_properties.iter() {
                let name = php::htmlspecialchars(&name.as_string(), php::Quotes::Both);
                php::trigger_error(format!("Style attribute '{name}' is not supported {support}"), Level::UserWarning);
            }
        }
        let forbidden_properties = config.get("CSS.ForbiddenProperties");
        if !forbidden_properties.is_null() {
            let forbidden_properties = forbidden_properties.lookup();
            self.info.retain(|name, _| !forbidden_properties.has(name));
        }
    }
}

impl Definition for CSSDefinition {
    fn create() -> Self {
        CSSDefinition { base: DefinitionBase { type_: "CSS", ..Default::default() }, info: PArray::new() }
    }
    fn base(&self) -> &DefinitionBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DefinitionBase {
        &mut self.base
    }

    /// Constructs the info array. The meat of this class.
    fn do_setup(&mut self, config: &Config) {
        self.info.set("text-align", enum_(&["left", "right", "center", "justify"], false));
        self.info.set("direction", enum_(&["ltr", "rtl"], false));
        let border_style = enum_(
            &["none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset"],
            false,
        );
        self.set(&["border-bottom-style", "border-right-style", "border-left-style", "border-top-style"], &border_style);
        self.info.set("border-style", rc(Multiple::new(border_style, 4)));
        self.info.set("clear", enum_(&["none", "left", "right", "both"], false));
        self.info.set("float", enum_(&["none", "left", "right"], false));
        self.info.set("font-style", enum_(&["normal", "italic", "oblique"], false));
        self.info.set("font-variant", enum_(&["normal", "small-caps"], false));
        let uri_or_none = composite(vec![enum_(&["none"], false), rc(CssURI::new())]);
        self.info.set("list-style-position", enum_(&["inside", "outside"], false));
        self.info.set(
            "list-style-type",
            enum_(
                &["disc", "circle", "square", "decimal", "lower-roman", "upper-roman", "lower-alpha", "upper-alpha", "none"],
                false,
            ),
        );
        self.info.set("list-style-image", uri_or_none.clone());
        self.info.set("list-style", rc(ListStyle::new(&self.info)));
        self.info.set("text-transform", enum_(&["capitalize", "uppercase", "lowercase", "none"], false));
        self.info.set("color", rc(Color::new()));
        self.info.set("background-image", uri_or_none);
        self.info.set("background-repeat", enum_(&["repeat", "repeat-x", "repeat-y", "no-repeat"], false));
        self.info.set("background-attachment", enum_(&["scroll", "fixed"], false));
        self.info.set("background-position", rc(BackgroundPosition::new()));
        self.info.set(
            "background-size",
            composite(vec![enum_(&["auto", "cover", "contain"], false), rc(Percentage::new(false)), rc(Length::new(None, None))]),
        );
        let border_color = composite(vec![enum_(&["transparent"], false), rc(Color::new())]);
        self.set(
            &["border-top-color", "border-bottom-color", "border-left-color", "border-right-color", "background-color"],
            &border_color,
        );
        self.info.set("background", rc(Background::new(&self.info)));
        self.info.set("border-color", rc(Multiple::new(border_color, 4)));
        let border_width = composite(vec![
            enum_(&["thin", "medium", "thick"], false),
            rc(Length::new(Some("0"), None)), //disallow negative
        ]);
        self.set(&["border-top-width", "border-bottom-width", "border-left-width", "border-right-width"], &border_width);
        self.info.set("border-width", rc(Multiple::new(border_width, 4)));
        self.info.set("letter-spacing", composite(vec![enum_(&["normal"], false), rc(Length::new(None, None))]));
        self.info.set("word-spacing", composite(vec![enum_(&["normal"], false), rc(Length::new(None, None))]));
        self.info.set(
            "font-size",
            composite(vec![
                enum_(&["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "larger", "smaller"], false),
                rc(Percentage::new(false)),
                rc(Length::new(None, None)),
            ]),
        );
        self.info.set(
            "line-height",
            composite(vec![
                enum_(&["normal"], false),
                rc(Number::new(true)), // no negatives
                rc(Length::new(Some("0"), None)),
                rc(Percentage::new(true)),
            ]),
        );
        let margin = composite(vec![rc(Length::new(None, None)), rc(Percentage::new(false)), enum_(&["auto"], false)]);
        self.set(&["margin-top", "margin-bottom", "margin-left", "margin-right"], &margin);
        // non-negative versions of margin
        self.info.set("margin", rc(Multiple::new(margin, 4)));
        let padding = composite(vec![rc(Length::new(Some("0"), None)), rc(Percentage::new(true))]);
        self.set(&["padding-top", "padding-bottom", "padding-left", "padding-right"], &padding);
        self.info.set("padding", rc(Multiple::new(padding, 4)));
        self.info.set("text-indent", composite(vec![rc(Length::new(None, None)), rc(Percentage::new(false))]));
        let trusted_wh = composite(vec![rc(Length::new(Some("0"), None)), rc(Percentage::new(true)), enum_(&["auto"], false)]);
        let trusted_min_wh = composite(vec![rc(Length::new(Some("0"), None)), rc(Percentage::new(true))]);
        let trusted_max_wh = composite(vec![rc(Length::new(Some("0"), None)), rc(Percentage::new(true)), enum_(&["none"], false)]);
        let max = config.get("CSS.MaxImgLength");
        let max = if max.is_null() { None } else { Some(max.to_php_string()) };
        let wh = match &max {
            None => trusted_wh,
            Some(m) => rc(Switch::new(
                "img",
                // For img tags:
                composite(vec![rc(Length::new(Some("0"), Some(m))), enum_(&["auto"], false)]),
                // For everyone else:
                trusted_wh,
            )),
        };
        self.set(&["width", "height"], &wh);
        let min_wh = match &max {
            None => trusted_min_wh,
            Some(m) => rc(Switch::new("img", rc(Length::new(Some("0"), Some(m))), trusted_min_wh)),
        };
        self.set(&["min-width", "min-height"], &min_wh);
        let max_wh = match &max {
            None => trusted_max_wh,
            Some(m) => rc(Switch::new(
                "img",
                composite(vec![rc(Length::new(Some("0"), Some(m))), enum_(&["none"], false)]),
                trusted_max_wh,
            )),
        };
        self.set(&["max-width", "max-height"], &max_wh);
        // https://www.w3.org/TR/css-sizing-4/#aspect-ratio
        self.info.set("aspect-ratio", rc(Multiple::new(composite(vec![rc(Ratio::new()), enum_(&["auto"], false)]), 4)));
        self.info.set("text-decoration", rc(TextDecoration::new()));
        self.info.set("text-decoration-line", enum_(&["none", "underline", "overline", "line-through"], false));
        self.info.set("text-decoration-style", enum_(&["solid", "double", "dotted", "dashed", "wavy"], false));
        self.info.set("text-decoration-color", rc(Color::new()));
        self.info.set(
            "text-decoration-thickness",
            composite(vec![rc(Length::new(None, None)), rc(Percentage::new(false)), enum_(&["auto", "from-font"], false)]),
        );
        self.info.set("font-family", rc(FontFamily::new()));
        // this could use specialized code
        self.info.set(
            "font-weight",
            enum_(
                &["normal", "bold", "bolder", "lighter", "100", "200", "300", "400", "500", "600", "700", "800", "900"],
                false,
            ),
        );
        // MUST be called after other font properties, as it references a CSSDefinition object
        self.info.set("font", rc(Font::new(&self.info)));
        // same here
        let border = rc(Border::new(&self.info));
        self.set(&["border", "border-bottom", "border-top", "border-left", "border-right"], &border);
        self.info.set("border-collapse", enum_(&["collapse", "separate"], false));
        self.info.set("caption-side", enum_(&["top", "bottom"], false));
        self.info.set("table-layout", enum_(&["auto", "fixed"], false));
        self.info.set(
            "vertical-align",
            composite(vec![
                enum_(&["baseline", "sub", "super", "top", "text-top", "middle", "bottom", "text-bottom"], false),
                rc(Length::new(None, None)),
                rc(Percentage::new(false)),
            ]),
        );
        self.info.set("border-spacing", rc(Multiple::new(rc(Length::new(None, None)), 2)));
        // These CSS properties don't work on many browsers, but we live in THE FUTURE!
        self.info.set("white-space", enum_(&["nowrap", "normal", "pre", "pre-wrap", "pre-line"], false));
        if config.get_bool("CSS.Proprietary") {
            self.do_setup_proprietary(config);
        }
        if config.get_bool("CSS.AllowTricky") {
            self.do_setup_tricky(config);
        }
        if config.get_bool("CSS.Trusted") {
            self.do_setup_trusted(config);
        }
        let allow_important = config.get_bool("CSS.AllowImportant");
        // wrap all attr-defs with decorator that handles !important
        for (_, v) in self.info.iter_mut() {
            *v = rc(ImportantDecorator::new(v.clone(), allow_important));
        }
        self.setup_config_stuff(config);
    }
}

