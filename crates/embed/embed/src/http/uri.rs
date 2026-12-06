//! `GuzzleHttp\Psr7\Uri` – the PSR-7 URI the Crawler's factories create (SilverStripe wires
//! Embed to a Guzzle client): lowercase scheme and host, no default port, percent-encoded path,
//! query and fragment.

use std::fmt;

/// A URI (`GuzzleHttp\Psr7\Uri`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uri {
    scheme: String,
    user_info: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: String,
    fragment: String,
}

const UNRESERVED_SUB_DELIMS: &str = "-._~!$&'()*+,;=";

/// rawurlencode() of the characters outside `allowed` (and of a % without two hex digits)
fn filter_component(s: &str, extra: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let ok = c.is_ascii_alphanumeric()
            || UNRESERVED_SUB_DELIMS.as_bytes().contains(&c)
            || extra.as_bytes().contains(&c)
            || (c == b'%' && i + 2 < b.len() + 0 && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit));
        if ok {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
        i += 1;
    }
    out
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        "ftp" => Some(21),
        "gopher" => Some(70),
        "nntp" => Some(119),
        "news" => Some(119),
        "telnet" => Some(23),
        "tn3270" => Some(23),
        "imap" => Some(143),
        "pop" => Some(110),
        "ldap" => Some(389),
        _ => None,
    }
}

/// MalformedUriException
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MalformedUri(pub String);

impl fmt::Display for MalformedUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Uri {
    /// new Uri($uri)
    pub fn parse(uri: &str) -> Result<Uri, MalformedUri> {
        let err = || MalformedUri(format!("Unable to parse URI: {uri}"));
        let mut u = Uri::default();
        if uri.is_empty() {
            return Ok(u);
        }
        let mut rest = uri;
        // fragment and query
        if let Some(p) = rest.find('#') {
            u.fragment = filter_component(&rest[p + 1..], "%:@/?");
            rest = &rest[..p];
        }
        if let Some(p) = rest.find('?') {
            u.query = filter_component(&rest[p + 1..], "%:@/?");
            rest = &rest[..p];
        }
        // scheme: the first segment holds a colon
        let first_segment_end = rest.find('/').unwrap_or(rest.len());
        if let Some(colon) = rest[..first_segment_end].find(':') {
            let scheme = &rest[..colon];
            if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
                return Err(err());
            }
            u.scheme = scheme.to_ascii_lowercase();
            rest = &rest[colon + 1..];
        }
        if let Some(after) = rest.strip_prefix("//") {
            let end = after.find('/').unwrap_or(after.len());
            let authority = &after[..end];
            rest = &after[end..];
            let host_port = match authority.rfind('@') {
                Some(at) => {
                    u.user_info = filter_component(&authority[..at], "%:");
                    &authority[at + 1..]
                }
                None => authority,
            };
            let (host, port) = if host_port.starts_with('[') {
                match host_port.find(']') {
                    Some(p) => (&host_port[..=p], host_port[p + 1..].strip_prefix(':')),
                    None => return Err(err()),
                }
            } else {
                match host_port.rfind(':') {
                    Some(p) => (&host_port[..p], Some(&host_port[p + 1..])),
                    None => (host_port, None),
                }
            };
            if host.bytes().any(|c| c <= 0x20 || c == 0x7f || matches!(c, b'@' | b'\\' | b'<' | b'>' | b'"' | b'`' | b'{' | b'}' | b'|' | b'^')) {
                return Err(err());
            }
            u.host = host.to_ascii_lowercase();
            if let Some(p) = port.filter(|p| !p.is_empty()) {
                u.port = Some(p.parse::<u16>().map_err(|_| err())?);
            }
        }
        u.path = filter_component(rest, "%:@/");
        u.remove_default_port();
        if u.host.is_empty() && (u.scheme == "http" || u.scheme == "https") {
            return Err(err());
        }
        Ok(u)
    }

    fn remove_default_port(&mut self) {
        if self.port.is_some() && self.port == default_port(&self.scheme) {
            self.port = None;
        }
    }

    /// `getScheme()`.
    pub fn get_scheme(&self) -> &str {
        &self.scheme
    }
    /// `getHost()`.
    pub fn get_host(&self) -> &str {
        &self.host
    }
    /// `getPort()` (`None` for no port or the scheme's default port).
    pub fn get_port(&self) -> Option<u16> {
        self.port
    }
    /// `getPath()`.
    pub fn get_path(&self) -> &str {
        &self.path
    }
    /// `getQuery()`.
    pub fn get_query(&self) -> &str {
        &self.query
    }
    /// `getFragment()`.
    pub fn get_fragment(&self) -> &str {
        &self.fragment
    }
    /// `getUserInfo()`.
    pub fn get_user_info(&self) -> &str {
        &self.user_info
    }

    /// getAuthority()
    pub fn get_authority(&self) -> String {
        let mut a = String::new();
        if !self.user_info.is_empty() {
            a.push_str(&self.user_info);
            a.push('@');
        }
        a.push_str(&self.host);
        if let Some(p) = self.port {
            a.push_str(&format!(":{p}"));
        }
        if self.host.is_empty() && self.user_info.is_empty() && self.port.is_none() {
            return String::new();
        }
        a
    }

    /// `withScheme()`.
    pub fn with_scheme(&self, scheme: &str) -> Uri {
        let mut u = self.clone();
        u.scheme = scheme.to_ascii_lowercase();
        u.remove_default_port();
        u
    }
    /// `withHost()`.
    pub fn with_host(&self, host: &str) -> Uri {
        let mut u = self.clone();
        u.host = host.to_ascii_lowercase();
        u
    }
    /// `withPort()`.
    pub fn with_port(&self, port: Option<u16>) -> Uri {
        let mut u = self.clone();
        u.port = port;
        u.remove_default_port();
        u
    }
    /// `withPath()`.
    pub fn with_path(&self, path: &str) -> Uri {
        let mut u = self.clone();
        u.path = filter_component(path, "%:@/");
        u
    }
    /// `withQuery()`.
    pub fn with_query(&self, query: &str) -> Uri {
        let mut u = self.clone();
        u.query = filter_component(query, "%:@/?");
        u
    }
    /// `withFragment()`.
    pub fn with_fragment(&self, fragment: &str) -> Uri {
        let mut u = self.clone();
        u.fragment = filter_component(fragment, "%:@/?");
        u
    }
}

impl fmt::Display for Uri {
    /// Uri::composeComponents()
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        if !self.scheme.is_empty() {
            s.push_str(&self.scheme);
            s.push(':');
        }
        let authority = self.get_authority();
        if !authority.is_empty() || self.scheme == "file" {
            s.push_str("//");
            s.push_str(&authority);
        }
        let mut path = self.path.clone();
        if !authority.is_empty() && !path.is_empty() && !path.starts_with('/') {
            path.insert(0, '/');
        } else if authority.is_empty() && path.starts_with("//") {
            path = format!("/{}", path.trim_start_matches('/'));
        }
        s.push_str(&path);
        if !self.query.is_empty() {
            s.push('?');
            s.push_str(&self.query);
        }
        if !self.fragment.is_empty() {
            s.push('#');
            s.push_str(&self.fragment);
        }
        f.write_str(&s)
    }
}

/// http_build_query() of string pairs (PHP_QUERY_RFC1738: spaces as +)
pub fn http_build_query(pairs: &[(String, String)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect::<Vec<_>>().join("&")
}

/// urlencode()
pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for c in s.bytes() {
        match c {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(c as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{c:02X}")),
        }
    }
    out
}

/// urldecode()
pub fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() + 0 && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit) => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// parse_str() for flat keys: the last value of a key wins, `a[]` keys are kept as written
pub fn parse_str(query: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for part in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        let k = urldecode(k);
        let v = urldecode(v);
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some(e) => e.1 = v,
            None => out.push((k, v)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_like_guzzle() {
        let u = Uri::parse("HTTPS://WWW.YouTube.com:443/watch?v=a b#x").unwrap();
        assert_eq!(u.to_string(), "https://www.youtube.com/watch?v=a%20b#x");
        assert_eq!(Uri::parse("http://h:8080/p").unwrap().get_port(), Some(8080));
        assert!(Uri::parse("http:///x").is_err());
        assert_eq!(Uri::parse("/a/b").unwrap().to_string(), "/a/b");
        assert_eq!(parse_str("a=1&b=x+y&a=2"), vec![("a".into(), "2".into()), ("b".into(), "x y".into())]);
    }
}
