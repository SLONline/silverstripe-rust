//! `HTMLPurifier_AttrDef_Lang`: validates the HTML attribute lang, effectively a language code.
//!
//! Built according to RFC 3066, which obsoleted RFC 1766

use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_Lang`
#[derive(Clone, Default)]
pub struct Lang {
    base: AttrDefBase,
}

impl Lang {
    /// `new HTMLPurifier_AttrDef_Lang()`
    pub fn new() -> Self {
        Lang::default()
    }
}

impl AttrDef for Lang {
    crate::attr_def_common!();
    fn validate(&self, string: &str, _config: &Config, _context: &Context) -> Option<String> {
        let string = php::trim(string);
        if string.is_empty() || string == "0" {
            return None;
        }
        let mut subtags: Vec<String> = string.split('-').map(String::from).collect();
        let num_subtags = subtags.len();
        // primary-subtag = 1*8ALPHA
        match subtags[0].len() {
            0 => return None,
            1 => {
                if !(subtags[0] == "x" || subtags[0] == "i") {
                    return None;
                }
            }
            2 | 3 => {
                if !php::ctype_alpha(&subtags[0]) {
                    return None;
                } else if !php::ctype_lower(&subtags[0]) {
                    subtags[0] = php::strtolower(&subtags[0]);
                }
            }
            _ => return None,
        }
        let mut new_string = subtags[0].clone();
        if num_subtags == 1 {
            return Some(new_string);
        }
        // subtag = 1*8(ALPHA / DIGIT)
        let length = subtags[1].len();
        if length == 0 || (length == 1 && subtags[1] != "x") || length > 8 || !php::ctype_alnum(&subtags[1]) {
            return Some(new_string);
        }
        if !php::ctype_lower(&subtags[1]) {
            subtags[1] = php::strtolower(&subtags[1]);
        }
        new_string.push('-');
        new_string.push_str(&subtags[1]);
        if num_subtags == 2 {
            return Some(new_string);
        }
        // process all other subtags, index 2 and up
        for sub in subtags.iter().skip(2) {
            let length = sub.len();
            if length == 0 || length > 8 || !php::ctype_alnum(sub) {
                return Some(new_string);
            }
            new_string.push('-');
            if !php::ctype_lower(sub) {
                new_string.push_str(&php::strtolower(sub));
            } else {
                new_string.push_str(sub);
            }
        }
        Some(new_string)
    }
}
