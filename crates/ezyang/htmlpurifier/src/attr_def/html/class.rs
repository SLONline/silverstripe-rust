//! `HTMLPurifier_AttrDef_HTML_Class`: implements special behavior for class attribute (normally NMTOKENS)

use crate::attr_def::html::nmtokens;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Value};

/// `HTMLPurifier_AttrDef_HTML_Class` (extends Nmtokens)
#[derive(Clone, Default)]
pub struct Class {
    base: AttrDefBase,
}

impl Class {
    /// `new HTMLPurifier_AttrDef_HTML_Class()`
    pub fn new() -> Self {
        Class::default()
    }
}

impl AttrDef for Class {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        nmtokens::validate_with(
            string,
            |s| {
                // really, this twiddle should be lazy loaded
                let name = config.get_html_definition().doctype.name.clone();
                if name == "XHTML 1.1" || name == "XHTML 2.0" {
                    nmtokens::split(s)
                } else {
                    php::split_pcre_space(s)
                }
            },
            |tokens| {
                let allowed = match config.get("Attr.AllowedClasses") {
                    Value::Null => None,
                    v => Some(v.lookup()),
                };
                let forbidden = config.get("Attr.ForbiddenClasses").lookup();
                let mut ret: Vec<String> = Vec::new();
                for token in tokens {
                    if allowed.as_ref().map(|a| a.isset(&token)).unwrap_or(true)
                        && !forbidden.isset(&token)
                        // We need this O(n) check because of PHP's array implementation that casts -0 to 0.
                        && !ret.contains(&token)
                    {
                        ret.push(token);
                    }
                }
                ret
            },
        )
    }
}
