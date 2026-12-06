//! `HTMLPurifier_AttrDef_HTML_Length`: validates the HTML type length (not to be confused with CSS's
//! length).
//!
//! This accepts integer pixels or percentages as lengths for certain HTML attributes.

use std::rc::Rc;

use crate::attr_def::html::pixels::{make_max, Pixels};
use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_HTML_Length` (extends Pixels)
#[derive(Clone, Default)]
pub struct Length {
    base: AttrDefBase,
    parent: Pixels,
}

impl Length {
    /// `new HTMLPurifier_AttrDef_HTML_Length($max)`
    pub fn new(max: Option<i64>) -> Self {
        Length { base: AttrDefBase::default(), parent: Pixels::new(max) }
    }
    /// `validate()` without configuration
    pub fn validate_length(&self, string: &str) -> Option<String> {
        let string = php::trim(string);
        if string.is_empty() {
            return None;
        }
        if let Some(r) = self.parent.validate_pixels(string) {
            return Some(r);
        }
        let length = string.len();
        let last_char = string.as_bytes()[length - 1];
        if last_char != b'%' {
            return None;
        }
        let points = &string[..length - 1];
        if !php::is_numeric(points) {
            return None;
        }
        let points = php::to_int(points);
        if points < 0 {
            return Some("0%".into());
        }
        if points > 100 {
            return Some("100%".into());
        }
        Some(format!("{points}%"))
    }
}

impl AttrDef for Length {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_length(string)
    }
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        Rc::new(Length::new(make_max(string)))
    }
}
