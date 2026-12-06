//! `HTMLPurifier_URIScheme_tel`: validates tel (for phone numbers).
//!
//! The relevant specifications for this protocol are RFC 3966 and RFC 5341, but this class takes a much
//! simpler approach: we normalize phone numbers so that they only include (possibly) a leading plus,
//! and then any number of digits and x'es.

use crate::config::Config;
use crate::context::Context;
use crate::php;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_tel`
pub struct Tel {
    base: URISchemeBase,
}

impl Tel {
    /// `new HTMLPurifier_URIScheme_tel()`
    pub fn new() -> Self {
        Tel { base: URISchemeBase { browsable: false, may_omit_host: true, ..Default::default() } }
    }
}

impl URIScheme for Tel {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.userinfo = None;
        uri.host = None;
        uri.port = None;
        // Delete all non-numeric characters, commas, and non-x characters from phone number, EXCEPT for a
        // leading plus sign.
        // (`preg_replace('/(?!^\+)[^\dx,]/', '', str_replace('X', 'x', rawurldecode($path)))`)
        let decoded = php::rawurldecode(&uri.path);
        let mut out = String::new();
        for (i, &c) in decoded.iter().enumerate() {
            let c = if c == b'X' { b'x' } else { c };
            if (i == 0 && c == b'+') || c.is_ascii_digit() || c == b'x' || c == b',' {
                out.push(c as char);
            }
        }
        uri.path = out;
        true
    }
}
