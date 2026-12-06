//! `HTMLPurifier_AttrDef_URI_IPv4`: validates an IPv4 address

use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// IPv4 regex
pub(crate) const IP4: &str = r"(?:(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9][0-9]|[0-9])\.(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9][0-9]|[0-9])\.(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9][0-9]|[0-9])\.(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9][0-9]|[0-9]))";

/// `HTMLPurifier_AttrDef_URI_IPv4`
#[derive(Clone, Default)]
pub struct IPv4 {
    base: AttrDefBase,
}

impl IPv4 {
    /// `new HTMLPurifier_AttrDef_URI_IPv4()`
    pub fn new() -> Self {
        IPv4::default()
    }
    /// `validate()` without configuration
    pub fn validate_ip(&self, a_ip: &str) -> Option<String> {
        static R: OnceLock<Regex> = OnceLock::new();
        // `#^ip4$#s`: PCRE's `$` also matches before a final newline
        let r = R.get_or_init(|| Regex::new(&format!(r"^{IP4}\n?\z")).unwrap());
        if r.is_match(a_ip) { Some(a_ip.to_string()) } else { None }
    }
}

impl AttrDef for IPv4 {
    crate::attr_def_common!();
    fn validate(&self, a_ip: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_ip(a_ip)
    }
}
