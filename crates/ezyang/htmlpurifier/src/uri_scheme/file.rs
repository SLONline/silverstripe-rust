//! `HTMLPurifier_URIScheme_file`: validates file as defined by RFC 1630 and RFC 1738.

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_file`
pub struct File {
    base: URISchemeBase,
}

impl File {
    /// `new HTMLPurifier_URIScheme_file()`
    pub fn new() -> Self {
        // Generally file:// URLs are not accessible from most machines, so placing them as an img src is
        // incorrect.
        File { base: URISchemeBase { browsable: false, may_omit_host: true, ..Default::default() } }
    }
}

impl URIScheme for File {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        // Authentication method is not supported
        uri.userinfo = None;
        // file:// makes no provisions for accessing the resource
        uri.port = None;
        // While it seems to work on Firefox, the querystring has no possible effect and is thus stripped.
        uri.query = None;
        true
    }
}
