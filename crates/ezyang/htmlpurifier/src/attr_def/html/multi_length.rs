//! `HTMLPurifier_AttrDef_HTML_MultiLength`: validates a MultiLength as defined by the HTML spec.
//!
//! A multilength is either a integer (pixel count), a percentage, or a relative number.

use std::rc::Rc;

use crate::attr_def::html::length::Length;
use crate::attr_def::html::pixels::make_max;
use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_HTML_MultiLength` (extends Length)
#[derive(Clone, Default)]
pub struct MultiLength {
    base: AttrDefBase,
    parent: Length,
}

impl MultiLength {
    /// `new HTMLPurifier_AttrDef_HTML_MultiLength($max)`
    pub fn new(max: Option<i64>) -> Self {
        MultiLength { base: AttrDefBase::default(), parent: Length::new(max) }
    }
}

impl AttrDef for MultiLength {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        let string = php::trim(string);
        if string.is_empty() {
            return None;
        }
        if let Some(r) = self.parent.validate_length(string) {
            return Some(r);
        }
        let length = string.len();
        let last_char = string.as_bytes()[length - 1];
        if last_char != b'*' {
            return None;
        }
        let int = &string[..length - 1];
        if int.is_empty() {
            return Some("*".into());
        }
        if !php::is_numeric(int) {
            return None;
        }
        let int = php::to_int(int);
        if int < 0 {
            return None;
        }
        if int == 0 {
            return Some("0".into());
        }
        if int == 1 {
            return Some("*".into());
        }
        Some(format!("{int}*"))
    }
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        Rc::new(MultiLength::new(make_max(string)))
    }
}
