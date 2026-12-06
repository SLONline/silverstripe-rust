//! `HTMLPurifier_AttrDef_Enum`: validates a keyword against a list of valid values.
//!
//! Do not use this class for regular strings, as it is not as fine-grained as other definitions.

use std::cell::RefCell;
use std::rc::Rc;

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_Enum`
#[derive(Clone)]
pub struct Enum {
    base: AttrDefBase,
    /// Lookup table of valid values.
    pub valid_values: RefCell<PArray<bool>>,
    /// Bool indicating whether or not enumeration is case sensitive.
    pub case_sensitive: bool,
}

impl Enum {
    /// `new HTMLPurifier_AttrDef_Enum($valid_values, $case_sensitive)`
    pub fn new<S: AsRef<str>>(valid_values: impl IntoIterator<Item = S>, case_sensitive: bool) -> Self {
        Enum { base: AttrDefBase::default(), valid_values: RefCell::new(PArray::lookup(valid_values)), case_sensitive }
    }
    /// the shared `validate()` (also used by subclasses)
    pub fn validate_enum(&self, string: &str) -> Option<String> {
        let mut string = php::trim(string).to_string();
        if !self.case_sensitive {
            // we may want to do full case-insensitive libraries
            if !php::ctype_lower(&string) {
                string = php::strtolower(&string);
            }
        }
        if self.valid_values.borrow().has(&php::Key::from_str(&string)) { Some(string) } else { None }
    }
}

impl AttrDef for Enum {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_enum(string)
    }
    /// `$string` is in format "foo,bar" or "s:foo,bar" (case sensitive)
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        let b = string.as_bytes();
        let (string, sensitive) =
            if b.len() > 2 && b[0] == b's' && b[1] == b':' { (&string[2..], true) } else { (string, false) };
        Rc::new(Enum::new(string.split(','), sensitive))
    }
}
