//! `Symfony\Component\DomCrawler\UriResolver` – resolves a URI against a base URI

use regex::Regex;

/// parse_url($uri, PHP_URL_SCHEME) !== null: a scheme followed by something that is not a port
pub fn has_scheme(uri: &str) -> bool {
    let Some(m) = Regex::new(r"^([A-Za-z][A-Za-z0-9+.\-]*):(.*)$").unwrap().captures(uri) else { return false };
    let rest = &m[2];
    let port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let looks_like_port = !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) && !rest.starts_with("//");
    !looks_like_port
}

/// parse_url($uri, PHP_URL_PATH)
fn url_path(uri: &str) -> Option<String> {
    let mut rest = uri.split(['?', '#']).next().unwrap_or("");
    if has_scheme(rest) {
        rest = &rest[rest.find(':').unwrap() + 1..];
    }
    if let Some(r) = rest.strip_prefix("//") {
        return r.find('/').map(|i| r[i..].to_string());
    }
    (!rest.is_empty()).then(|| rest.to_string())
}

/// `UriResolver`.
pub struct UriResolver;

impl UriResolver {
    /// resolve($uri, $baseUri)
    pub fn resolve(uri: &str, base_uri: Option<&str>) -> Result<String, String> {
        let uri = uri.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
        // absolute URL?
        let probe = if uri.contains(['?', '#']) { uri.to_string() } else { format!("{uri}#") };
        if has_scheme(&probe) {
            return Ok(uri.to_string());
        }
        let Some(base_uri) = base_uri else {
            return Err("The URI is relative, so you must define its base URI passing an absolute URL.".into());
        };
        // empty URI
        if uri.is_empty() {
            return Ok(Self::cleanup_anchor(base_uri).to_string());
        }
        // an anchor
        if uri.starts_with('#') {
            return Ok(format!("{}{uri}", Self::cleanup_anchor(base_uri)));
        }
        let base_uri_cleaned = Self::cleanup_uri(base_uri);
        if uri.starts_with('?') {
            return Ok(format!("{base_uri_cleaned}{uri}"));
        }
        // absolute URL with relative schema
        if uri.starts_with("//") {
            let scheme = Regex::new(r"^([^/]*)//.*$").unwrap().replace(base_uri_cleaned, "$1").to_string();
            return Ok(format!("{scheme}{uri}"));
        }
        let base_uri_cleaned = Regex::new(r"^(.*?//[^/]*)(?:/.*)?$").unwrap().replace(base_uri_cleaned, "$1").to_string();
        // relative path
        let pos = uri.find(['?', '#']).unwrap_or(uri.len());
        let query_and_fragment = &uri[pos..];
        let uri = &uri[..pos];
        let path = if uri.starts_with('/') {
            Self::canonicalize_path(uri)
        } else {
            let path = url_path(&base_uri[base_uri_cleaned.len().min(base_uri.len())..]).unwrap_or_default();
            let dir = match path.rfind('/') {
                Some(i) => &path[..i],
                None => "",
            };
            Self::canonicalize_path(&format!("{dir}/{uri}"))
        };
        let slash = if path.is_empty() || !path.starts_with('/') { "/" } else { "" };
        Ok(format!("{base_uri_cleaned}{slash}{path}{query_and_fragment}"))
    }

    /// canonicalizePath(): the `.` and `..` segments resolved
    fn canonicalize_path(path: &str) -> String {
        if path.is_empty() || path == "/" {
            return path.to_string();
        }
        let mut path = path.to_string();
        if path.ends_with("/.") || path.ends_with("/..") {
            path.push('/');
        }
        let mut output: Vec<&str> = vec![];
        for segment in path.split('/') {
            if segment == ".." {
                if output.len() > 1 {
                    output.pop();
                }
            } else if segment != "." {
                output.push(segment);
            }
        }
        output.join("/")
    }

    fn cleanup_uri(uri: &str) -> &str {
        Self::cleanup_query(Self::cleanup_anchor(uri))
    }

    fn cleanup_query(uri: &str) -> &str {
        uri.split('?').next().unwrap_or("")
    }

    fn cleanup_anchor(uri: &str) -> &str {
        uri.split('#').next().unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve() {
        let b = Some("http://localhost/foo/bar?x=1#a");
        let r = |u: &str| UriResolver::resolve(u, b).unwrap();
        assert_eq!(r(""), "http://localhost/foo/bar?x=1");
        assert_eq!(r("#c"), "http://localhost/foo/bar?x=1#c");
        assert_eq!(r("?y=2"), "http://localhost/foo/bar?y=2");
        assert_eq!(r("baz"), "http://localhost/foo/baz");
        assert_eq!(r("../baz"), "http://localhost/baz");
        assert_eq!(r("/a/./b/../c?q"), "http://localhost/a/c?q");
        assert_eq!(r("//other/x"), "http://other/x");
        assert_eq!(r("https://x.y/z"), "https://x.y/z");
        assert_eq!(UriResolver::resolve("x", Some("http://localhost")).unwrap(), "http://localhost/x");
    }
}
