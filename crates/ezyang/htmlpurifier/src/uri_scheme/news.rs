//! `HTMLPurifier_URIScheme_news`: validates news (Usenet) as defined by generic RFC 1738

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_news`
pub struct News {
    base: URISchemeBase,
}

impl News {
    /// `new HTMLPurifier_URIScheme_news()`
    pub fn new() -> Self {
        News { base: URISchemeBase { browsable: false, may_omit_host: true, ..Default::default() } }
    }
}

impl URIScheme for News {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.userinfo = None;
        uri.host = None;
        uri.port = None;
        uri.query = None;
        // typecode check needed on path
        true
    }
}
