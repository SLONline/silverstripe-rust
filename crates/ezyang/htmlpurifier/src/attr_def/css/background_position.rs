//! `HTMLPurifier_AttrDef_CSS_BackgroundPosition`: validates the value of background-position.
//
// Note: the CSS definition allows for any combination of keywords and lengths/percentages, but the code
// below follows the stricter CSS 2.1 production.

use crate::attr_def::css::length::Length;
use crate::attr_def::css::percentage::Percentage;
use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_BackgroundPosition`
#[derive(Clone, Default)]
pub struct BackgroundPosition {
    base: AttrDefBase,
    length: Length,
    percentage: Percentage,
}

impl BackgroundPosition {
    /// `new HTMLPurifier_AttrDef_CSS_BackgroundPosition()`
    pub fn new() -> Self {
        BackgroundPosition { base: AttrDefBase::default(), length: Length::new(None, None), percentage: Percentage::new(false) }
    }
}

impl AttrDef for BackgroundPosition {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        let string = parse_cdata(string);
        let bits = string.split(' ');
        // keywords: h, v, ch, cv (horizontal, vertical, center for the first and second values)
        let mut kh: Option<String> = None;
        let mut kv: Option<String> = None;
        let mut kch: Option<String> = None;
        let mut kcv: Option<String> = None;
        let mut measures: std::collections::VecDeque<String> = Default::default();
        let mut i = 0;
        for bit in bits {
            if bit.is_empty() {
                continue;
            }
            // test for keyword
            let lbit = if php::ctype_lower(bit) { bit.to_string() } else { php::strtolower(bit) };
            let status = match lbit.as_str() {
                "top" | "bottom" => Some("v"),
                "left" | "right" => Some("h"),
                "center" => Some("c"),
                _ => None,
            };
            if let Some(mut status) = status {
                if status == "c" {
                    status = if i == 0 { "ch" } else { "cv" };
                }
                match status {
                    "h" => kh = Some(lbit.clone()),
                    "v" => kv = Some(lbit.clone()),
                    "ch" => kch = Some(lbit.clone()),
                    _ => kcv = Some(lbit.clone()),
                }
                i += 1;
            }
            // test for length
            if let Some(r) = self.length.validate_length(bit) {
                measures.push_back(r);
                i += 1;
            }
            // test for percentage
            if let Some(r) = self.percentage.validate_percentage(bit) {
                measures.push_back(r);
                i += 1;
            }
        }
        if i == 0 {
            return None;
        } // no valid values were caught
        let truthy = |s: &Option<String>| s.as_deref().map(|x| !x.is_empty() && x != "0").unwrap_or(false);
        let mut ret: Vec<String> = Vec::new();
        // first keyword
        if truthy(&kh) {
            ret.push(kh.clone().unwrap());
        } else if truthy(&kch) {
            ret.push(kch.clone().unwrap());
            kcv = None; // prevent re-use: center = center center
        } else if let Some(m) = measures.pop_front() {
            ret.push(m);
        }
        if truthy(&kv) {
            ret.push(kv.unwrap());
        } else if truthy(&kcv) {
            ret.push(kcv.unwrap());
        } else if let Some(m) = measures.pop_front() {
            ret.push(m);
        }
        if ret.is_empty() {
            return None;
        }
        Some(ret.join(" "))
    }
}
