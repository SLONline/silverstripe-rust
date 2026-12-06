//! `HTMLPurifier_AttrDef_URI_Email_SimpleCheck`: primitive email validation class based on the regexp
//! found at <http://www.regular-expressions.info/email.html>

use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_URI_Email_SimpleCheck`
#[derive(Clone, Default)]
pub struct SimpleCheck {
    base: AttrDefBase,
}

impl SimpleCheck {
    /// `new HTMLPurifier_AttrDef_URI_Email_SimpleCheck()`
    pub fn new() -> Self {
        SimpleCheck::default()
    }
}

impl AttrDef for SimpleCheck {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        // no support for named mailboxes i.e. "Bob <bob@example.com>" that needs more percent encoding to
        // be done
        if string.is_empty() {
            return None;
        }
        let string = php::trim(string);
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"(?i)^[A-Z0-9._%-]+@[A-Z0-9.-]+\.[A-Z]{2,4}\n?\z").unwrap());
        if r.is_match(string) { Some(string.to_string()) } else { None }
    }
}
