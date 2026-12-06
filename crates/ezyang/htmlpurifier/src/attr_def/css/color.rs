//! `HTMLPurifier_AttrDef_CSS_Color`: validates Color as defined by CSS.

use std::cell::RefCell;
use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::css::alpha_value::AlphaValue;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray, Scalar, Value};

thread_local! {
    /// the function's `static $colors` (the keywords of the first configuration that validates a color)
    static COLORS: RefCell<Option<PArray<Value>>> = const { RefCell::new(None) };
}

/// `HTMLPurifier_AttrDef_CSS_Color`
#[derive(Clone, Default)]
pub struct Color {
    base: AttrDefBase,
    alpha: AlphaValue,
}

impl Color {
    /// `new HTMLPurifier_AttrDef_CSS_Color()`
    pub fn new() -> Self {
        Color::default()
    }

    /// `validate()`
    pub fn validate_color(&self, color: &str, config: &Config) -> Option<String> {
        let colors = COLORS.with(|c| {
            c.borrow_mut()
                .get_or_insert_with(|| match config.get("Core.ColorKeywords") {
                    Value::Arr(a) => a,
                    _ => PArray::new(),
                })
                .clone()
        });
        let mut color = php::trim(color).to_string();
        if color.is_empty() {
            return None;
        }
        let lower = php::strtolower(&color);
        if let Some(v) = colors.get(&php::Key::from_str(&lower)) {
            if !v.is_null() {
                return Some(v.to_php_string());
            }
        }
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"(rgb|rgba|hsl|hsla)\(").unwrap());
        if let Some(m) = r.captures(&color) {
            let length = color.len();
            if color.find(')') != Some(length - 1) {
                return None;
            }
            let function = m.get(1).unwrap().as_str().to_string();
            let mut parameters_size = 3;
            let mut alpha_channel = false;
            if function.ends_with('a') {
                parameters_size = 4;
                alpha_channel = true;
            }
            // Allowed types for values: parameter_position => [type => max_value]
            let mut allowed_types: [Vec<(&str, i64)>; 3] = [
                vec![("percentage", 100), ("integer", 255)],
                vec![("percentage", 100), ("integer", 255)],
                vec![("percentage", 100), ("integer", 255)],
            ];
            let mut allow_different_types = false;
            if function.contains("hsl") {
                allowed_types = [vec![("integer", 360)], vec![("percentage", 100)], vec![("percentage", 100)]];
                allow_different_types = true;
            }
            let values = php::trim_chars(&color.replace(function.as_str(), ""), " ()").to_string();
            let parts: Vec<&str> = values.split(',').collect();
            if parts.len() != parameters_size {
                return None;
            }
            let mut type_: Option<&str> = None;
            let mut new_parts: Vec<String> = Vec::new();
            let count = parts.len();
            for (idx, part) in parts.iter().enumerate() {
                let i = idx + 1;
                let part = php::trim(part);
                if part.is_empty() {
                    return None;
                }
                // different check for alpha channel
                if alpha_channel && i == count {
                    let result = self.alpha.validate_alpha(part)?;
                    new_parts.push(result);
                    continue;
                }
                let current_type = if part.ends_with('%') { "percentage" } else { "integer" };
                let allowed = &allowed_types[i - 1];
                let max_value = match allowed.iter().find(|(t, _)| *t == current_type) {
                    None => return None,
                    Some((_, m)) => *m,
                };
                if type_.is_none() {
                    type_ = Some(current_type);
                }
                if !allow_different_types && type_ != Some(current_type) {
                    return None;
                }
                if current_type == "integer" {
                    // Return value between range 0 -> $max_value
                    let v = Scalar::max(Scalar::min(Scalar::S(part.to_string()), Scalar::I(max_value)), Scalar::I(0));
                    new_parts.push(v.to_int().to_string());
                } else {
                    let p = php::rtrim_chars(part, "%").to_string();
                    let v = Scalar::max(Scalar::min(Scalar::S(p), Scalar::I(max_value)), Scalar::I(0));
                    new_parts.push(format!("{}%", php::float_to_string(v.to_float())));
                }
            }
            let new_values = new_parts.join(",");
            color = format!("{function}({new_values})");
        } else {
            // hexadecimal handling
            let hex = if color.as_bytes()[0] == b'#' {
                color[1..].to_string()
            } else {
                let h = color.clone();
                color = format!("#{color}");
                h
            };
            let length = hex.len();
            if length != 3 && length != 6 {
                return None;
            }
            if !php::ctype_xdigit(&hex) {
                return None;
            }
        }
        Some(color)
    }
}

impl AttrDef for Color {
    crate::attr_def_common!();
    fn validate(&self, color: &str, config: &Config, _context: &Context) -> Option<String> {
        self.validate_color(color, config)
    }
}
