//! `HTMLPurifier_URIScheme_https`: validates https (Secure HTTP) according to http scheme.

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_scheme::http::Http;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_https` (extends http)
pub struct Https {
    parent: Http,
}

impl Https {
    /// `new HTMLPurifier_URIScheme_https()`
    pub fn new() -> Self {
        let mut parent = Http::new();
        parent.base.default_port = Some(443);
        parent.base.secure = true;
        Https { parent }
    }
}

impl URIScheme for Https {
    fn props(&self) -> &URISchemeBase {
        &self.parent.base
    }
    fn do_validate(&self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        self.parent.do_validate(uri, config, context)
    }
}
