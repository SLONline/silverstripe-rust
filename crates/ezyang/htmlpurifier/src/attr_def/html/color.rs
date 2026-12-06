//! `HTMLPurifier_AttrDef_HTML_Color`: validates a color according to the HTML spec.

use std::cell::RefCell;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray, Value};

thread_local! {
    /// the function's `static $colors`
    static COLORS: RefCell<Option<PArray<Value>>> = const { RefCell::new(None) };
}

/// `HTMLPurifier_AttrDef_HTML_Color`
#[derive(Clone, Default)]
pub struct Color {
    base: AttrDefBase,
}

impl Color {
    /// `new HTMLPurifier_AttrDef_HTML_Color()`
    pub fn new() -> Self {
        Color::default()
    }
}

impl AttrDef for Color {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        let colors = COLORS.with(|c| {
            c.borrow_mut()
                .get_or_insert_with(|| match config.get("Core.ColorKeywords") {
                    Value::Arr(a) => a,
                    _ => PArray::new(),
                })
                .clone()
        });
        let string = php::trim(string);
        if string.is_empty() || string == "0" {
            return None;
        }
        let lower = php::strtolower(string);
        if let Some(v) = colors.get(&php::Key::from_str(&lower)) {
            if !v.is_null() {
                return Some(v.to_php_string());
            }
        }
        let hex = if string.as_bytes()[0] == b'#' { &string[1..] } else { string };
        let length = hex.len();
        if length != 3 && length != 6 {
            return None;
        }
        if !php::ctype_xdigit(hex) {
            return None;
        }
        let hex = if length == 3 {
            let h = hex.as_bytes();
            let d = |c: u8| format!("{0}{0}", c as char);
            format!("{}{}{}", d(h[0]), d(h[1]), d(h[2]))
        } else {
            hex.to_string()
        };
        Some(format!("#{hex}"))
    }
}
