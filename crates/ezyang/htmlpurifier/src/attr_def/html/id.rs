//! `HTMLPurifier_AttrDef_HTML_ID`: validates the HTML attribute ID.
//!
//! Note: this has no reference to the IDAccumulator outside of the context; the accumulator is
//! registered by the AttrValidator.

use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Level, Value};

/// `HTMLPurifier_AttrDef_HTML_ID`
#[derive(Clone, Default)]
pub struct ID {
    base: AttrDefBase,
    /// Determines whether or not we're validating an ID in a CSS selector context.
    selector: bool,
}

impl ID {
    /// `new HTMLPurifier_AttrDef_HTML_ID($selector)`
    pub fn new(selector: bool) -> Self {
        ID { base: AttrDefBase::default(), selector }
    }
}

impl AttrDef for ID {
    crate::attr_def_common!();
    fn validate(&self, id: &str, config: &Config, context: &Context) -> Option<String> {
        if !self.selector && !config.get_bool("Attr.EnableID") {
            return None;
        }
        let mut id = php::trim(id).to_string(); // trim it first
        if id.is_empty() {
            return None;
        }
        let prefix = config.get("Attr.IDPrefix").to_php_string();
        if !prefix.is_empty() {
            let prefix = format!("{prefix}{}", config.get("Attr.IDPrefixLocal").to_php_string());
            // prevent re-appending the prefix
            if !id.starts_with(&prefix) {
                id = format!("{prefix}{id}");
            }
        } else if config.get("Attr.IDPrefixLocal") != Value::s("") {
            php::trigger_error("%Attr.IDPrefixLocal cannot be used unless %Attr.IDPrefix is set", Level::UserWarning);
        }
        let id_accumulator = if !self.selector {
            let acc = context.id_accumulator.get();
            if acc.borrow().ids.isset(&id) {
                return None;
            }
            Some(acc)
        } else {
            None
        };
        if config.get("Attr.ID.HTML5") == Value::Bool(true) {
            static R: OnceLock<Regex> = OnceLock::new();
            let r = R.get_or_init(|| Regex::new(r"[\t\n\x0b\x0c ]").unwrap());
            if r.is_match(&id) {
                return None;
            }
        } else if php::ctype_alpha(&id) {
            // OK
        } else {
            // primitive style of regexps, I suppose
            if !id.as_bytes().first().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
                return None;
            }
            // not used ctype_alnum() because of the colon/hyphen/underscore/period
            let trim = php::trim_chars(&id, "A..Za..z0..9:-._");
            if !trim.is_empty() {
                return None;
            }
        }
        let regexp = config.get("Attr.IDBlacklistRegexp");
        if regexp.truthy() && php::preg_match(&regexp.to_php_string(), &id) {
            return None;
        }
        if let Some(acc) = id_accumulator {
            acc.borrow_mut().add(&id);
        }
        // if no change was made to the ID, return the result as is, else return the new id if stripping
        // whitespace made it valid, or return false.
        Some(id)
    }
}
