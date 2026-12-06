//! `HTMLPurifier_AttrDef_CSS_Ident`: validates based on {ident} CSS grammar production

use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_Ident`
#[derive(Clone, Default)]
pub struct Ident {
    base: AttrDefBase,
}

impl Ident {
    /// `new HTMLPurifier_AttrDef_CSS_Ident()`
    pub fn new() -> Self {
        Ident::default()
    }
}

impl AttrDef for Ident {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        let string = php::trim(string);
        // early abort: '' and '0' (strings that convert to false) are invalid
        if string.is_empty() || string == "0" {
            return None;
        }
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"^(-?[A-Za-z_][A-Za-z_\-0-9]*)\n?\z").unwrap());
        if !r.is_match(string) {
            return None;
        }
        Some(string.to_string())
    }
}
