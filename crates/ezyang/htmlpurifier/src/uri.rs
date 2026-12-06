//! `HTMLPurifier_URI`: HTML Purifier's internal representation of a URI.
//!
//! Internal data-structures are completely escaped. If the data needs to be used in a non-URI context
//! (which is especially important for authority) the data must be decoded.

use std::rc::Rc;

use crate::attr_def::uri::host::Host;
use crate::config::Config;
use crate::context::Context;
use crate::percent_encoder::PercentEncoder;
use crate::php::{self, Level};
use crate::uri_scheme::URIScheme;
use crate::uri_scheme_registry::URISchemeRegistry;

/// `HTMLPurifier_URI`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct URI {
    /// scheme
    pub scheme: Option<String>,
    /// userinfo
    pub userinfo: Option<String>,
    /// host
    pub host: Option<String>,
    /// port
    pub port: Option<i64>,
    /// path
    pub path: String,
    /// query
    pub query: Option<String>,
    /// fragment
    pub fragment: Option<String>,
}

impl URI {
    /// `new HTMLPurifier_URI(...)`: the scheme is lower-cased
    pub fn new(
        scheme: Option<String>,
        userinfo: Option<String>,
        host: Option<String>,
        port: Option<i64>,
        path: String,
        query: Option<String>,
        fragment: Option<String>,
    ) -> URI {
        let scheme = scheme.map(|s| if php::ctype_lower(&s) { s } else { php::strtolower(&s) });
        URI { scheme, userinfo, host, port, path, query, fragment }
    }

    /// Retrieves a scheme object corresponding to the URI's scheme/default
    pub fn get_scheme_obj(&self, config: &Config, context: &Context) -> Option<Rc<dyn URIScheme>> {
        let registry = URISchemeRegistry::instance();
        if let Some(scheme) = &self.scheme {
            // invalid scheme, fail
            registry.get_scheme(Some(scheme), config, context)
        } else {
            // no scheme: retrieve the default one
            let def = config.get_uri_definition();
            let scheme_obj = def.get_default_scheme(config, context);
            if scheme_obj.is_none() {
                if let Some(ds) = &def.default_scheme {
                    php::trigger_error(format!("Default scheme object \"{ds}\" was not readable"), Level::UserWarning);
                } // suppress error if it's null
                return None;
            }
            scheme_obj
        }
    }

    /// Generic validation method applicable for all schemes. May modify this URI in order to get it into a
    /// compliant form.
    pub fn validate(&mut self, config: &Config, context: &Context) -> bool {
        // ABNF definitions from RFC 3986
        let chars_sub_delims = config.get_str("URI.AllowedSymbols");
        let chars_pchar = format!("{chars_sub_delims}:@");

        // validate host
        if let Some(h) = &self.host {
            let host_def = Host::new();
            self.host = host_def.validate_host(h, config, context);
        }

        // validate scheme
        // NOTE: It's not appropriate to check whether or not this scheme is in our registry, since a URIFilter
        // may convert it into something we do allow.

        // munge entire URI if necessary
        if (self.scheme.is_some() && self.host.is_none()) || self.host.as_deref() == Some("") {
            // only for schemes that have no host; e.g. "http:"... with a host of "" the scheme is the default
            let def = config.get_uri_definition();
            if def.default_scheme == self.scheme {
                self.scheme = None;
            }
        }

        // validate username
        if let Some(u) = &self.userinfo {
            let encoder = PercentEncoder::new(Some(&format!("{chars_sub_delims}:")));
            self.userinfo = Some(encoder.encode(u));
        }

        // validate port
        if let Some(p) = self.port {
            if !(1..=65535).contains(&p) {
                self.port = None;
            }
        }

        // validate path
        let segments_encoder = PercentEncoder::new(Some(&format!("{chars_pchar}/")));
        if self.host.is_some() {
            // this catches $this->host === ''
            // path-abempty (hier and relative)
            // http://www.example.com/my/path
            // //www.example.com/my/path (looks odd, but works, and recognized by most browsers)
            // (this set is valid or invalid on a scheme by scheme basis, so we'll deal with it later)
            // file:///my/path
            // ///my/path
            self.path = segments_encoder.encode(&self.path);
        } else if !self.path.is_empty() {
            let b = self.path.as_bytes();
            if b[0] == b'/' {
                // path-absolute (hier and relative)
                // http:/my/path
                // /my/path
                if b.len() >= 2 && b[1] == b'/' {
                    // This could happen if both the host gets stripped out
                    // http://my/path
                    // //my/path
                    self.path = String::new();
                } else {
                    self.path = segments_encoder.encode(&self.path);
                }
            } else if self.scheme.is_some() {
                // path-rootless (hier)
                // http:my/path
                // Short circuit evaluation means we don't need to check nz
                self.path = segments_encoder.encode(&self.path);
            } else {
                // path-noscheme (relative)
                // my/path
                // (once again, not checking nz)
                let segment_nc_encoder = PercentEncoder::new(Some(&format!("{chars_sub_delims}@")));
                match self.path.find('/') {
                    Some(c) => {
                        let first = segment_nc_encoder.encode(php::substr_bytes(&self.path, 0, c));
                        let rest = segments_encoder.encode(php::substr_bytes(&self.path, c, self.path.len()));
                        self.path = first + &rest;
                    }
                    None => self.path = segment_nc_encoder.encode(&self.path),
                }
            }
        } else {
            // path-empty (hier and relative)
            self.path = String::new(); // just to be safe
        }

        // qf = query and fragment
        let qf_encoder = PercentEncoder::new(Some(&format!("{chars_pchar}/?")));
        if let Some(q) = &self.query {
            self.query = Some(qf_encoder.encode(q));
        }
        if let Some(f) = &self.fragment {
            self.fragment = Some(qf_encoder.encode(f));
        }
        true
    }

    /// Convert URI back to string
    pub fn to_string(&self) -> String {
        // reconstruct authority
        let mut authority: Option<String> = None;
        // there is a rendering difference between a null authority (http:foo-bar) and an empty string
        // authority (http:///foo-bar).
        if let Some(host) = &self.host {
            let mut a = String::new();
            if let Some(u) = &self.userinfo {
                a.push_str(u);
                a.push('@');
            }
            a.push_str(host);
            if let Some(p) = self.port {
                a.push(':');
                a.push_str(&p.to_string());
            }
            authority = Some(a);
        }

        // Reconstruct the result
        // One might wonder about parsing quirks from browsers after this reconstruction. Unfortunately, parsing
        // behavior depends on what *scheme* was employed (file:///foo is handled *very* differently than
        // http:///foo), so unfortunately we have to defer to the schemes to do the right thing.
        let mut result = String::new();
        if let Some(s) = &self.scheme {
            result.push_str(s);
            result.push(':');
        }
        if let Some(a) = &authority {
            result.push_str("//");
            result.push_str(a);
        }
        result.push_str(&self.path);
        if let Some(q) = &self.query {
            result.push('?');
            result.push_str(q);
        }
        if let Some(f) = &self.fragment {
            result.push('#');
            result.push_str(f);
        }
        result
    }

    /// Returns true if this URL might be considered a 'local' URL given the current context. This is true
    /// when the host is null, or when it matches the host supplied to the configuration.
    ///
    /// Note that this does not do any scheme checking, so it is mostly only appropriate for metadata that
    /// doesn't care about protocol security. isBenign is probably what you actually want.
    pub fn is_local(&self, config: &Config, _context: &Context) -> bool {
        if self.host.is_none() {
            return true;
        }
        let uri_def = config.get_uri_definition();
        uri_def.host == self.host
    }

    /// Returns true if this URL should be considered a 'benign' URL, that is:
    ///
    /// - It is a local URL (isLocal), and
    /// - It has a equal or better level of security
    pub fn is_benign(&self, config: &Config, context: &Context) -> bool {
        if !self.is_local(config, context) {
            return false;
        }
        let scheme_obj = match self.get_scheme_obj(config, context) {
            Some(s) => s,
            None => return false, // conservative approach
        };
        let current_scheme_obj = config.get_uri_definition().get_default_scheme(config, context);
        let current_secure = current_scheme_obj.map(|s| s.props().secure).unwrap_or(false);
        if current_secure && !scheme_obj.props().secure {
            return false;
        }
        true
    }
}
