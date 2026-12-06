//! `HTMLPurifier_AttrDef_HTML_Nmtokens`: validates contents based on NMTOKENS attribute type.

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_HTML_Nmtokens`
#[derive(Clone, Default)]
pub struct Nmtokens {
    base: AttrDefBase,
}

impl Nmtokens {
    /// `new HTMLPurifier_AttrDef_HTML_Nmtokens()`
    pub fn new() -> Self {
        Nmtokens::default()
    }
}

/// Splits a space separated list of tokens into its constituent parts.
///
/// `preg_match_all('/(?:(?<=\s)|\A)((?:--|-?[A-Za-z_])[A-Za-z_\-0-9]*)(?:(?=\s)|\z)/', ...)`: whole
/// whitespace-separated chunks that are valid names (as of PHP 5.3 / PCRE \s has no Unicode meaning here)
pub fn split(string: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = string.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if php::is_pcre_space(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && !php::is_pcre_space(b[i]) {
            i += 1;
        }
        let chunk = &b[start..i];
        if is_name(chunk) {
            out.push(php::substr_bytes(string, start, i).to_string());
        }
    }
    out
}

fn is_name(c: &[u8]) -> bool {
    let rest_ok = |r: &[u8]| r.iter().all(|x| x.is_ascii_alphanumeric() || *x == b'_' || *x == b'-');
    if c.starts_with(b"--") {
        return rest_ok(&c[2..]);
    }
    let r = if c.first() == Some(&b'-') { &c[1..] } else { c };
    match r.first() {
        Some(x) if x.is_ascii_alphabetic() || *x == b'_' => rest_ok(&r[1..]),
        _ => false,
    }
}

/// the shared `validate()`: trims, splits, filters and joins
pub fn validate_with(
    string: &str,
    split: impl FnOnce(&str) -> Vec<String>,
    filter: impl FnOnce(Vec<String>) -> Vec<String>,
) -> Option<String> {
    let string = php::trim(string);
    // early abort: '' and '0' (strings that convert to false) are invalid
    if string.is_empty() || string == "0" {
        return None;
    }
    let tokens = split(string);
    let tokens = filter(tokens);
    if tokens.is_empty() {
        return None;
    }
    Some(tokens.join(" "))
}

impl AttrDef for Nmtokens {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        validate_with(string, split, |t| t)
    }
}
