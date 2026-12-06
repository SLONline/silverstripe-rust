//! `HTMLPurifier_AttrDef_CSS_URI`: validates a URI in CSS syntax, which uses url('http://example.com')
//!
//! While theoretically speaking a URI in a CSS document could be non-embedded, as of CSS2 there is no
//! such usage so we're generalizing it. This may need to be changed in the future.
//!
//! The way that url() is parsed is technically wrong: it treats everything in between the parentheses
//! as the URI.

use crate::attr_def::uri::URI as UriDef;
use crate::attr_def::{expand_css_escape, parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_URI` (extends AttrDef_URI)
#[derive(Clone)]
pub struct URI {
    base: AttrDefBase,
    parent: UriDef,
}

impl Default for URI {
    fn default() -> Self {
        URI::new()
    }
}

impl URI {
    /// `new HTMLPurifier_AttrDef_CSS_URI()`
    pub fn new() -> Self {
        URI { base: AttrDefBase::default(), parent: UriDef::new(true) } // always embedded
    }
}

impl AttrDef for URI {
    crate::attr_def_common!();
    fn validate(&self, uri_string: &str, config: &Config, context: &Context) -> Option<String> {
        // parse the URI out of the string and then pass it onto the parent object
        let uri_string = parse_cdata(uri_string);
        if !uri_string.starts_with("url(") {
            return None;
        }
        let uri_string = &uri_string[4..];
        if uri_string.is_empty() {
            return None;
        }
        let new_length = uri_string.len() - 1;
        if uri_string.as_bytes()[new_length] != b')' {
            return None;
        }
        let mut uri = php::trim(php::substr_bytes(uri_string, 0, new_length)).to_string();
        if !uri.is_empty() && uri != "0" && (uri.as_bytes()[0] == b'\'' || uri.as_bytes()[0] == b'"') {
            let quote = uri.as_bytes()[0];
            let new_length = uri.len() - 1;
            if uri.as_bytes()[new_length] != quote {
                return None;
            }
            uri = php::substr(&uri, 1, Some(new_length as i64 - 1)).to_string();
        }
        let uri = expand_css_escape(&uri);
        let result = self.parent.validate_uri(&uri, config, context)?;
        // extra sanity check; should have been done by URI
        let result = result.replace(['"', '\\', '\n', '\x0c', '\r'], "");
        // suspicious characters are ()'; we're going to percent encode them for safety.
        let result = php::strtr(&result, &[("(", "%28"), (")", "%29"), ("'", "%27")]);
        // there's an extra bug where ampersands lose their escaping on an innerHTML cycle, so a very unlucky
        // query parameter could then change the meaning of the URL. Unfortunately, there's not much we can do
        // about that...
        Some(format!("url(\"{result}\")"))
    }
}
