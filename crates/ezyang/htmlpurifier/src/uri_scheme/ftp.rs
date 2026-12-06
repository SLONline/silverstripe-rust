//! `HTMLPurifier_URIScheme_ftp`: validates ftp (File Transfer Protocol) URIs as defined by generic
//! RFC 1738.

use crate::config::Config;
use crate::context::Context;
use crate::php;
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_ftp`
pub struct Ftp {
    base: URISchemeBase,
}

impl Ftp {
    /// `new HTMLPurifier_URIScheme_ftp()`
    pub fn new() -> Self {
        Ftp { base: URISchemeBase { default_port: Some(21), browsable: true, hierarchical: true, ..Default::default() } }
    }
}

impl URIScheme for Ftp {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        uri.query = None;
        // typecode check
        let semicolon_pos = php::strrpos(&uri.path, ";"); // reverse
        if let Some(pos) = semicolon_pos {
            let type_ = php::substr_bytes(&uri.path, pos + 1, uri.path.len()).to_string(); // no semicolon
            uri.path = php::substr_bytes(&uri.path, 0, pos).to_string();
            let mut type_ret = String::new();
            if type_.contains('=') {
                // figure out whether or not the declaration is correct
                let (key, typecode) = type_.split_once('=').unwrap();
                if key != "type" {
                    // invalid key, tack it back on encoded
                    uri.path.push_str("%3B");
                    uri.path.push_str(&type_);
                } else if typecode == "a" || typecode == "i" || typecode == "d" {
                    type_ret = format!(";type={typecode}");
                }
            } else {
                uri.path.push_str("%3B");
                uri.path.push_str(&type_);
            }
            uri.path = uri.path.replace(';', "%3B");
            uri.path.push_str(&type_ret);
        }
        true
    }
}
