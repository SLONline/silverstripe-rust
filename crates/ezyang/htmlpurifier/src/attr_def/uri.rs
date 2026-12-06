//! `HTMLPurifier_AttrDef_URI`: validates a URI as defined by RFC 3986.
//!
//! Scheme-specific mechanics deferred to HTMLPurifier_URIScheme subclasses

pub mod email;
pub mod host;
pub mod ipv4;
pub mod ipv6;

use std::rc::Rc;

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::uri_parser::URIParser;

/// `HTMLPurifier_AttrDef_URI`
#[derive(Clone)]
pub struct URI {
    base: AttrDefBase,
    parser: URIParser,
    embeds_resource: bool,
}

impl URI {
    /// `new HTMLPurifier_AttrDef_URI($embeds_resource)`: does the URI here result in an extra HTTP request?
    pub fn new(embeds_resource: bool) -> Self {
        URI { base: AttrDefBase::default(), parser: URIParser::new(), embeds_resource }
    }

    /// the shared `validate()` (also used by the CSS URI definition)
    pub fn validate_uri(&self, uri: &str, config: &Config, context: &Context) -> Option<String> {
        if config.get_bool("URI.Disable") {
            return None;
        }
        let uri = parse_cdata(uri);
        // parse the URI
        let mut uri = self.parser.parse(&uri)?;
        // add embedded flag to context for validators
        context.embedded_uri.register(self.embeds_resource);
        let mut ok = false;
        loop {
            // generic validation
            if !uri.validate(config, context) {
                break;
            }
            // chained filtering
            let uri_def = config.get_uri_definition();
            if !uri_def.filter(&mut uri, config, context) {
                break;
            }
            // scheme-specific validation
            let scheme_obj = match uri.get_scheme_obj(config, context) {
                None => break,
                Some(s) => s,
            };
            if self.embeds_resource && !scheme_obj.props().browsable {
                break;
            }
            if !scheme_obj.validate(&mut uri, config, context) {
                break;
            }
            // Post chained filtering
            if !uri_def.post_filter(&mut uri, config, context) {
                break;
            }
            // survived gauntlet
            ok = true;
            break;
        }
        context.embedded_uri.destroy();
        if !ok {
            return None;
        }
        // back to string
        Some(uri.to_string())
    }
}

impl AttrDef for URI {
    crate::attr_def_common!();
    fn validate(&self, uri: &str, config: &Config, context: &Context) -> Option<String> {
        self.validate_uri(uri, config, context)
    }
    fn make(&self, _this: &AttrDefRef, string: &str) -> AttrDefRef {
        let embeds = string == "embedded";
        Rc::new(URI::new(embeds))
    }
}
