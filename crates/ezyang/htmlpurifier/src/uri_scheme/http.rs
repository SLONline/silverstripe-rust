//! `HTMLPurifier_URIScheme_http`: validates http (HyperText Transfer Protocol) as defined by RFC 2616

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_http`
pub struct Http {
    pub(crate) base: URISchemeBase,
}

impl Http {
    /// `new HTMLPurifier_URIScheme_http()`
    pub fn new() -> Self {
        Http { base: URISchemeBase { default_port: Some(80), browsable: true, hierarchical: true, ..Default::default() } }
    }
}

impl URIScheme for Http {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.userinfo = None;
        true
    }
}
