//! `HTMLPurifier_AttrDef_HTML_FrameTarget`: special-case enum attribute definition that lazy loads
//! allowed frame targets

use std::cell::RefCell;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_HTML_FrameTarget` (extends Enum)
#[derive(Clone, Default)]
pub struct FrameTarget {
    base: AttrDefBase,
    /// the valid values, loaded at the first validation (None is PHP's false)
    valid_values: RefCell<Option<PArray<bool>>>,
}

impl FrameTarget {
    /// `new HTMLPurifier_AttrDef_HTML_FrameTarget()`
    pub fn new() -> Self {
        FrameTarget::default()
    }
}

impl AttrDef for FrameTarget {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        if self.valid_values.borrow().is_none() {
            *self.valid_values.borrow_mut() = Some(config.get_lookup("Attr.AllowedFrameTargets"));
        }
        // Enum::validate, case-insensitive
        let mut string = php::trim(string).to_string();
        if !php::ctype_lower(&string) {
            string = php::strtolower(&string);
        }
        let ok = self.valid_values.borrow().as_ref().map(|v| v.isset(&string)).unwrap_or(false);
        if ok { Some(string) } else { None }
    }
}
