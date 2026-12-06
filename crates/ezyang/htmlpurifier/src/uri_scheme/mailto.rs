//! `HTMLPurifier_URIScheme_mailto`: validates mailto (for E-mail) according to RFC 2368
//!
//! The PHP class is a stub that does not validate the address itself.

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_mailto`
pub struct Mailto {
    base: URISchemeBase,
}

impl Mailto {
    /// `new HTMLPurifier_URIScheme_mailto()`
    pub fn new() -> Self {
        Mailto { base: URISchemeBase { browsable: false, may_omit_host: true, ..Default::default() } }
    }
}

impl URIScheme for Mailto {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.userinfo = None;
        uri.host = None;
        uri.port = None;
        // we need to validate path against RFC 2368's addr-spec
        true
    }
}
