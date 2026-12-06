//! `HTMLPurifier_AttrDef_CSS`: validates the HTML attribute style, otherwise known as CSS.
//!
//! We don't implement the whole CSS specification, so it might be difficult to reuse this component in
//! the context of validating actual stylesheet declarations.
//!
//! If we were really serious about validating the CSS, we would tokenize the styles and then parse the
//! tokens. Obviously, we are not doing that. Doing that could seriously harm performance, but would make
//! these components a lot more viable for a CSS filtering solution.

pub mod alpha_value;
pub mod background;
pub mod background_position;
pub mod border;
pub mod color;
pub mod composite;
pub mod deny_element_decorator;
pub mod filter;
pub mod font;
pub mod font_family;
pub mod ident;
pub mod important_decorator;
pub mod length;
pub mod list_style;
pub mod multiple;
pub mod number;
pub mod percentage;
pub mod ratio;
pub mod text_decoration;
pub mod uri;

use crate::attr_def::r#enum::Enum;
use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_CSS`
#[derive(Clone, Default)]
pub struct CSS {
    base: AttrDefBase,
}

impl CSS {
    /// `new HTMLPurifier_AttrDef_CSS()`
    pub fn new() -> Self {
        CSS::default()
    }
}

impl AttrDef for CSS {
    crate::attr_def_common!();
    fn validate(&self, css: &str, config: &Config, context: &Context) -> Option<String> {
        let css = parse_cdata(css);
        let definition = config.get_css_definition();
        let allow_duplicates = config.get_bool("CSS.AllowDuplicates");
        let universal_attrdef = Enum::new(["initial", "inherit", "unset"], false);

        // According to the CSS2.1 spec, the places where a non-delimiting semicolon can appear are in
        // strings (delimited by double/single quotes) and in URLs.
        let b = css.as_bytes();
        let len = b.len();
        let mut accum: Vec<u8> = Vec::new();
        let mut declarations: Vec<String> = Vec::new();
        let mut quoted: Option<u8> = None;
        let mut i = 0;
        while i < len {
            let c = php::strcspn(&css, ";'\"", i);
            accum.extend_from_slice(&b[i..i + c]);
            i += c;
            if i == len {
                break;
            }
            let d = b[i];
            if let Some(q) = quoted {
                accum.push(d);
                if d == q {
                    quoted = None;
                }
            } else if d == b';' {
                declarations.push(String::from_utf8_lossy(&accum).into_owned());
                accum.clear();
            } else {
                accum.push(d);
                quoted = Some(d);
            }
            i += 1;
        }
        if !accum.is_empty() {
            declarations.push(String::from_utf8_lossy(&accum).into_owned());
        }

        let mut propvalues: PArray<String> = PArray::new();
        let mut new_declarations = String::new();
        // `$property = false` is registered by reference: the context follows the variable
        context.current_css_property.register(None);

        for declaration in &declarations {
            if declaration.is_empty() || declaration == "0" {
                continue;
            }
            match declaration.find(':') {
                None | Some(0) => continue,
                _ => {}
            }
            let (property, value) = declaration.split_once(':').unwrap();
            let mut property = php::trim(property).to_string();
            context.current_css_property.set(Some(property.clone()));
            let value = php::trim(value).to_string();
            let mut ok = false;
            loop {
                if definition.info.has_s(&property) {
                    ok = true;
                    break;
                }
                if php::ctype_lower(&property) {
                    break;
                }
                property = php::strtolower(&property);
                context.current_css_property.set(Some(property.clone()));
                if definition.info.has_s(&property) {
                    ok = true;
                    break;
                }
                break;
            }
            if !ok {
                continue;
            }
            // inefficient call, since the validator will do this again
            let mut result = universal_attrdef.validate_enum(&value);
            if result.is_none() {
                result = definition.info.get_s(&property).unwrap().validate(&value, config, context);
            }
            let result = match result {
                None => continue,
                Some(r) => r,
            };
            if allow_duplicates {
                new_declarations.push_str(&format!("{property}:{result};"));
            } else {
                propvalues.set(property.as_str(), result);
            }
        }

        context.current_css_property.destroy();

        // procedure does not write the new CSS simultaneously, so it's slightly inefficient, but it's the
        // only way to prevent duplicates. Perhaps config to optimize it, but not now.
        for (prop, value) in propvalues.iter() {
            new_declarations.push_str(&format!("{prop}:{value};"));
        }
        if new_declarations.is_empty() { None } else { Some(new_declarations) }
    }
}
