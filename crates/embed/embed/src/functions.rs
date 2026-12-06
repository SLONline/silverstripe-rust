//! `Embed\functions.php` – clean(), html(), resolveUri(), isHttp(), resolvePath(), cleanPath(),
//! matchPath(), getDirectory(), isEmpty()

use std::sync::OnceLock;

use regex::Regex;

use crate::http::uri::Uri;

/// html_entity_decode($value, ENT_QUOTES | ENT_SUBSTITUTE | ENT_HTML401)
pub fn html_entity_decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let decoded = rest[1..].find(';').filter(|&e| e > 0 && e <= 32).and_then(|e| {
            let name = &rest[1..=e];
            let ch = if let Some(num) = name.strip_prefix('#') {
                let n = if let Some(h) = num.strip_prefix(['x', 'X']) {
                    u32::from_str_radix(h, 16).ok()
                } else if num.bytes().all(|b| b.is_ascii_digit()) {
                    num.parse::<u32>().ok()
                } else {
                    None
                };
                n.filter(|&n| n != 0 && !(0xD800..=0xDFFF).contains(&n) && !(0x80..=0x9f).contains(&n)).and_then(char::from_u32).map(|c| c.to_string())
            } else {
                crate::entities401::ENTITIES.binary_search_by(|(k, _)| k.cmp(&name)).ok().map(|i| crate::entities401::ENTITIES[i].1.to_string())
            };
            ch.map(|c| (c, e + 2))
        });
        match decoded {
            Some((c, len)) => {
                out.push_str(&c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// strip_tags()
pub fn strip_tags(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'<' {
            let next = b.get(i + 1).copied();
            // "<" followed by whitespace is not a tag
            if next.is_none_or(|n| n.is_ascii_whitespace()) {
                out.push(c);
                i += 1;
                continue;
            }
            if b[i..].starts_with(b"<!--") {
                match b.get(i + 4..).and_then(|r| r.windows(3).position(|w| w == b"-->")) {
                    Some(e) => i = i + 4 + e + 3,
                    None => i = b.len(),
                }
                continue;
            }
            let mut depth = 0;
            let mut quote: Option<u8> = None;
            i += 1;
            while i < b.len() {
                let d = b[i];
                match quote {
                    Some(q) => {
                        if d == q {
                            quote = None;
                        }
                    }
                    None => match d {
                        b'"' | b'\'' => quote = Some(d),
                        b'<' => depth += 1,
                        b'>' => {
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    },
                }
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// PHP trim() characters
fn php_trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B'))
}

/// clean($value, $allowHTML): trimmed, entities decoded and tags stripped (unless HTML), single
/// spaces; null when empty
pub fn clean(value: &str, allow_html: bool) -> Option<String> {
    let mut value = php_trim(value).to_string();
    if !allow_html {
        value = html_entity_decode(&value);
        // A "<" before a digit, space or "=" (like in "=<250A") is plain text
        let mut protected = String::with_capacity(value.len());
        let chars: Vec<char> = value.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            let next = chars.get(i + 1);
            if *c == '<' && next.is_none_or(|n| n.is_ascii_digit() || n.is_whitespace() || *n == '=') {
                protected.push('\u{E000}');
            } else {
                protected.push(*c);
            }
        }
        value = strip_tags(&protected).replace('\u{E000}', "<");
    }
    static WS: OnceLock<Regex> = OnceLock::new();
    let replaced = WS.get_or_init(|| Regex::new(r"\s+").unwrap()).replace_all(&value, " ");
    let value = php_trim(&replaced).to_string();
    (!value.is_empty()).then_some(value)
}

/// htmlspecialchars() (ENT_QUOTES | ENT_SUBSTITUTE | ENT_HTML401)
pub fn htmlspecialchars(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// An attribute value of html()
#[derive(Clone, Debug, PartialEq)]
pub enum Attr {
    /// `null`: the attribute is left out.
    Null,
    /// A boolean attribute: `true` writes the name only, `false` leaves it out.
    Bool(bool),
    /// A string value (HTML-escaped).
    Str(String),
    /// An int value.
    Int(i64),
}

impl From<&str> for Attr {
    fn from(s: &str) -> Attr {
        Attr::Str(s.to_string())
    }
}

impl From<Option<i64>> for Attr {
    fn from(v: Option<i64>) -> Attr {
        v.map_or(Attr::Null, Attr::Int)
    }
}

impl From<Option<String>> for Attr {
    fn from(v: Option<String>) -> Attr {
        v.map_or(Attr::Null, Attr::Str)
    }
}

/// html($tagName, $attributes, $content): null skipped, true as a bare name, false skipped
pub fn html(tag_name: &str, attributes: &[(&str, Attr)], content: Option<&str>) -> String {
    let mut html = format!("<{tag_name}");
    for (name, value) in attributes {
        match value {
            Attr::Null | Attr::Bool(false) => continue,
            Attr::Bool(true) => html.push_str(&format!(" {name}")),
            Attr::Str(s) => html.push_str(&format!(" {name}=\"{}\"", htmlspecialchars(s))),
            Attr::Int(i) => html.push_str(&format!(" {name}=\"{i}\"")),
        }
    }
    if tag_name == "img" {
        return format!("{html} />");
    }
    format!("{html}>{}</{tag_name}>", content.unwrap_or(""))
}

/// resolveUri($base, $uri)
pub fn resolve_uri(base: &Uri, uri: &Uri) -> Uri {
    let mut uri = uri.with_path(&resolve_path(base.get_path(), uri.get_path()));
    if uri.get_host().is_empty() {
        uri = uri.with_host(base.get_host()).with_port(base.get_port());
    }
    if uri.get_scheme().is_empty() {
        uri = uri.with_scheme(base.get_scheme());
    }
    uri.with_path(&clean_path(Some(uri.get_path()))).with_fragment("")
}

/// isHttp($uri): no scheme, or http(s)
pub fn is_http(uri: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    match R.get_or_init(|| Regex::new(r"^(\w+):").unwrap()).captures(uri) {
        Some(m) => matches!(m[1].to_ascii_lowercase().as_str(), "http" | "https"),
        None => true,
    }
}

/// resolvePath($base, $path)
pub fn resolve_path(base: &str, path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    if path.starts_with('/') {
        return path.to_string();
    }
    let base = if !base.ends_with('/') { base.rfind('/').map(|p| &base[..p]).unwrap_or("") } else { base };
    let path = format!("{base}/{path}");
    let mut absolutes: Vec<&str> = vec![];
    for part in path.split('/').filter(|p| !p.is_empty()) {
        match part {
            "." => continue,
            ".." => {
                absolutes.pop();
            }
            _ => absolutes.push(part),
        }
    }
    absolutes.join("/")
}

/// cleanPath($path): "/" when empty, no repeated slashes, no `;jsessionid=…`
pub fn clean_path(path: Option<&str>) -> String {
    let Some(path) = path.filter(|p| !p.is_empty()) else { return "/".into() };
    static SLASHES: OnceLock<Regex> = OnceLock::new();
    let mut path = SLASHES.get_or_init(|| Regex::new(r"/{2,}").unwrap()).replace_all(path, "/").into_owned();
    if path.contains(";jsessionid=") {
        static JS: OnceLock<Regex> = OnceLock::new();
        path = JS.get_or_init(|| Regex::new(r"(?is)^(.*)(;jsessionid=.*)$").unwrap()).replace(&path, "$1").into_owned();
    }
    path
}

/// matchPath($pattern, $subject): `*` as a wildcard, case-insensitive
pub fn match_path(pattern: &str, subject: &str) -> bool {
    let pattern = regex::escape(pattern).replace("\\*", ".*");
    Regex::new(&format!("(?i)^{pattern}$")).is_ok_and(|r| r.is_match(subject))
}

/// getDirectory($path, $position)
pub fn get_directory(path: &str, position: usize) -> Option<String> {
    path.split('/').nth(position + 1).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(clean("  a &amp; <b>b</b>\n c ", false).as_deref(), Some("a & b c"));
        assert_eq!(clean("x =<250A", false).as_deref(), Some("x =<250A"));
        assert_eq!(clean("   ", false), None);
        assert_eq!(html("img", &[("src", "a\"b".into()), ("alt", Attr::Null), ("width", Some(3).into())], None), "<img src=\"a&quot;b\" width=\"3\" />");
        assert_eq!(html("video", &[("src", "x".into()), ("controls", Attr::Bool(true))], None), "<video src=\"x\" controls></video>");
        assert_eq!(resolve_path("/a/b/c", "../d"), "a/d");
        let base = Uri::parse("https://example.com/a/b").unwrap();
        assert_eq!(resolve_uri(&base, &Uri::parse("img/x.png#f").unwrap()).to_string(), "https://example.com/a/img/x.png");
        assert_eq!(resolve_uri(&base, &Uri::parse("//cdn.example.com//x").unwrap()).to_string(), "https://cdn.example.com/x");
        assert!(is_http("/x") && is_http("HTTPS://a") && !is_http("javascript:alert(1)"));
    }
}
