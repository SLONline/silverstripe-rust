//! `HTMLPurifier_AttrDef_HTML_Bool`: validates a boolean attribute

use std::rc::Rc;

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_HTML_Bool`
#[derive(Clone)]
pub struct Bool {
    base: AttrDefBase,
    /// the attribute name (None is PHP's false)
    name: Option<String>,
}

impl Bool {
    /// `new HTMLPurifier_AttrDef_HTML_Bool($name)`
    pub fn new(name: Option<&str>) -> Self {
        Bool { base: AttrDefBase::minimized(), name: name.map(String::from) }
    }
}

impl AttrDef for Bool {
    crate::attr_def_common!();
    fn validate(&self, _string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.name.clone()
    }
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        Rc::new(Bool::new(Some(string)))
    }
}
