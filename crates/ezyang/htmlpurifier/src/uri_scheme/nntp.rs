//! `HTMLPurifier_URIScheme_nntp`: validates nntp (Network News Transfer Protocol) as defined by generic
//! RFC 1738

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_nntp`
pub struct Nntp {
    base: URISchemeBase,
}

impl Nntp {
    /// `new HTMLPurifier_URIScheme_nntp()`
    pub fn new() -> Self {
        Nntp { base: URISchemeBase { default_port: Some(119), browsable: false, ..Default::default() } }
    }
}

impl URIScheme for Nntp {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.userinfo = None;
        uri.query = None;
        true
    }
}
