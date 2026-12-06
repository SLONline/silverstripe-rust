//! `HTMLPurifier_URIScheme`: validator for the components of a URI for a specific scheme

pub mod data;
pub mod file;
pub mod ftp;
pub mod http;
pub mod https;
pub mod mailto;
pub mod news;
pub mod nntp;
pub mod tel;

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;

/// The properties of a scheme.
#[derive(Clone, Debug, Default)]
pub struct URISchemeBase {
    /// Scheme's default port (integer). If an explicit port number is specified that coincides with the
    /// default port, it will be elided.
    pub default_port: Option<i64>,
    /// Whether or not URIs of this scheme are locatable by a browser
    /// http and ftp are accessible, while mailto and news are not.
    pub browsable: bool,
    /// Whether or not data transmitted over this scheme is encrypted. https is secure, http is not.
    pub secure: bool,
    /// Whether or not the URI always uses <hier_part>, resolves edge cases with making relative URIs
    /// absolute
    pub hierarchical: bool,
    /// Whether or not the URI may omit a hostname when the scheme is explicitly specified, ala
    /// file:///path/to/file. As of writing, 'file' is the only scheme that browsers support his properly.
    pub may_omit_host: bool,
}

/// `HTMLPurifier_URIScheme` (abstract)
pub trait URIScheme {
    /// the scheme's properties
    fn props(&self) -> &URISchemeBase;
    /// Validates the components of a URI for a specific scheme.
    fn do_validate(&self, uri: &mut URI, config: &Config, context: &Context) -> bool;
    /// Public interface for validating components of a URI. Performs a bunch of default actions. Don't
    /// overload this method.
    fn validate(&self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        let p = self.props();
        if p.default_port == uri.port {
            uri.port = None;
        }
        // kludge: browsers do funny things when the scheme but not the authority is set
        if (!p.may_omit_host
            // if the scheme is present, a missing host is always in error
            && (uri.scheme.is_some() && (uri.host.as_deref() == Some("") || uri.host.is_none())))
            // if the scheme is not present, a *blank* host is in error, since this translates into '///path'
            // which most browsers interpret as being 'http://path'.
            || (uri.scheme.is_none() && uri.host.as_deref() == Some(""))
        {
            loop {
                if uri.scheme.is_none() {
                    if php::substr(&uri.path, 0, Some(2)) != "//" {
                        uri.host = None;
                        break;
                    }
                    // URI is '////path', so we cannot nullify the host to preserve semantics. Try expanding
                    // the hostname instead (fall through)
                }
                // first see if we can manually insert a hostname
                match config.get_opt_str("URI.Host") {
                    Some(host) => uri.host = Some(host),
                    // we can't do anything sensible, reject the URL.
                    None => return false,
                }
                break;
            }
        }
        self.do_validate(uri, config, context)
    }
}

use crate::php;
