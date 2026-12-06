//! `HTMLPurifier_AttrDef_HTML_LinkTypes`: validates a rel/rev link attribute against a directive of
//! allowed values

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_HTML_LinkTypes`
#[derive(Clone)]
pub struct LinkTypes {
    base: AttrDefBase,
    /// Name config attribute to pull.
    name: &'static str,
}

impl LinkTypes {
    /// `new HTMLPurifier_AttrDef_HTML_LinkTypes($name)`: 'rel' or 'rev'
    pub fn new(name: &str) -> Self {
        let name = match name {
            "rel" => "AllowedRel",
            "rev" => "AllowedRev",
            _ => php::throw("Exception", "Unrecognized attribute name for link relationship."),
        };
        LinkTypes { base: AttrDefBase::default(), name }
    }
}

impl AttrDef for LinkTypes {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        let allowed = config.get(&format!("Attr.{}", self.name));
        if !allowed.truthy() {
            return None;
        }
        let allowed = allowed.lookup();
        let string = parse_cdata(string);
        // `$ret_lookup` keeps first insertion order
        let mut ret_lookup: PArray<bool> = PArray::new();
        for part in string.split(' ') {
            let part = php::strtolower(php::trim(part));
            if !allowed.isset(&part) {
                continue;
            }
            ret_lookup.set(part.as_str(), true);
        }
        if ret_lookup.is_empty() {
            return None;
        }
        Some(ret_lookup.keys().map(|k| k.as_string()).collect::<Vec<_>>().join(" "))
    }
}
