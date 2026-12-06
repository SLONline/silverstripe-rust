//! `HTMLPurifier_URIParser`: parses a URI into the components and fragment identifier as specified by
//! RFC 3986.

use std::sync::OnceLock;

use regex::Regex;

use crate::percent_encoder::PercentEncoder;
use crate::uri::URI;

/// `HTMLPurifier_URIParser`
#[derive(Clone, Debug, Default)]
pub struct URIParser {
    /// Instance of HTMLPurifier_PercentEncoder to do normalization with.
    percent_encoder: PercentEncoder,
}

fn regexes() -> &'static (Regex, Regex) {
    static R: OnceLock<(Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            // Notice that the scheme is lowercase, but the regex is case-insensitive... Also, more
            // characters than in RFC 3986's grammar are accepted, since only "valid" ones get through later.
            Regex::new(concat!(
                r#"^(([a-zA-Z0-9\.\+\-]+):)?"#, // 2. Scheme
                r#"(//([^/?#"<>]*))?"#,         // 4. Authority
                r#"([^?#"<>]*)"#,               // 5. Path
                r#"(\?([^#"<>]*))?"#,           // 7. Query
                r#"(#([^"<>]*))?"#,             // 8. Fragment
            ))
            .unwrap(),
            Regex::new(r"^((.+?)@)?(\[[^\]]+\]|[^:]*)(:([0-9]*))?").unwrap(),
        )
    })
}

/// PHP's `empty()` for a string from a match array
fn php_empty(s: Option<&str>) -> bool {
    matches!(s, None | Some("") | Some("0"))
}

impl URIParser {
    /// `new HTMLPurifier_URIParser()`
    pub fn new() -> Self {
        URIParser { percent_encoder: PercentEncoder::new(None) }
    }

    /// Parses a URI. Returns None (PHP false) on failure.
    pub fn parse(&self, uri: &str) -> Option<URI> {
        let uri = self.percent_encoder.normalize(uri);
        let (r_uri, r_authority) = regexes();
        let m = r_uri.captures(&uri)?;
        let g = |i: usize| m.get(i).map(|x| x.as_str());
        let scheme = if !php_empty(g(1)) { g(2).map(String::from) } else { None };
        let authority = if !php_empty(g(3)) { Some(g(4).unwrap_or("").to_string()) } else { None };
        let path = g(5).unwrap_or("").to_string();
        let query = if !php_empty(g(6)) { Some(g(7).unwrap_or("").to_string()) } else { None };
        let fragment = if !php_empty(g(8)) { Some(g(9).unwrap_or("").to_string()) } else { None };

        let (userinfo, host, port) = match authority {
            Some(authority) => {
                // Parse the authority
                match r_authority.captures(&authority) {
                    Some(a) => {
                        let ga = |i: usize| a.get(i).map(|x| x.as_str());
                        let userinfo = if !php_empty(ga(1)) { ga(2).map(String::from) } else { None };
                        let host = if !php_empty(ga(3)) { ga(3).unwrap().to_string() } else { String::new() };
                        let port = if !php_empty(ga(4)) { Some(crate::php::to_int(ga(5).unwrap_or(""))) } else { None };
                        (userinfo, Some(host), port)
                    }
                    None => (None, Some(String::new()), None),
                }
            }
            None => (None, None, None),
        };
        Some(URI::new(scheme, userinfo, host, port, path, query, fragment))
    }
}
