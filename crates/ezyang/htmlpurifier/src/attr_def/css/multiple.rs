//! `HTMLPurifier_AttrDef_CSS_Multiple`: framework class for strings that involve multiple values.
//!
//! Certain CSS properties such as border-width and margin allow multiple lengths to be specified. This
//! class can take a vanilla border-width definition and multiply it, usually into a max of four.
//!
//! Note: this class only allows spaces as the separator.

use crate::attr_def::{munge_rgb, parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_Multiple`
#[derive(Clone)]
pub struct Multiple {
    base: AttrDefBase,
    /// Instance of component definition to defer validation to.
    pub single: AttrDefRef,
    /// Max number of values allowed.
    pub max: usize,
}

impl Multiple {
    /// `new HTMLPurifier_AttrDef_CSS_Multiple($single, $max)`
    pub fn new(single: AttrDefRef, max: usize) -> Self {
        Multiple { base: AttrDefBase::default(), single, max }
    }
}

impl AttrDef for Multiple {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        let string = munge_rgb(&parse_cdata(string));
        if string.is_empty() {
            return None;
        }
        let parts: Vec<&str> = string.split(' ').collect(); // parseCDATA replaced \r, \t and \n
        let mut final_ = String::new();
        let mut num = 0;
        let mut i = 0;
        while i < parts.len() && num < self.max {
            if php::ctype_space(parts[i]) {
                i += 1;
                continue;
            }
            if let Some(result) = self.single.validate(parts[i], config, context) {
                final_.push_str(&result);
                final_.push(' ');
                num += 1;
            }
            i += 1;
        }
        if final_.is_empty() {
            return None;
        }
        Some(php::rtrim(&final_).to_string())
    }
}
