//! `SilverStripe\Core\Convert` – the conversions used by forms.

pub use crate::view::dbfield::raw2xml;

/// Convert::raw2att()
pub fn raw2att(val: &str) -> String {
    raw2xml(val)
}

/// Convert::raw2htmlid()
pub fn raw2htmlid(val: &str) -> String {
    static RE1: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE2: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re1 = RE1.get_or_init(|| regex::Regex::new(r"[^a-zA-Z0-9\-_:.]+").unwrap());
    let re2 = RE2.get_or_init(|| regex::Regex::new(r"_+").unwrap());
    let v = re1.replace_all(val, "_");
    re2.replace_all(&v, "_").trim_matches('_').to_string()
}

/// `htmlentities($s, ENT_COMPAT, 'UTF-8')`: `&`, `"`, `<`, `>` and every character with an HTML 4.01 named entity
pub fn htmlentities_compat(s: &str) -> String {
    use std::collections::HashMap;
    static MAP: std::sync::OnceLock<HashMap<char, &'static str>> = std::sync::OnceLock::new();
    let map = MAP.get_or_init(|| {
        crate::view::entities401::ENTITIES
            .iter()
            .filter(|(name, _)| !name.starts_with('#') && *name != "apos")
            .filter_map(|(name, ch)| {
                let mut it = ch.chars();
                let c = it.next()?;
                it.next().is_none().then_some((c, *name))
            })
            .collect()
    });
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match map.get(&c) {
            Some(name) => {
                out.push('&');
                out.push_str(name);
                out.push(';');
            }
            None => out.push(c),
        }
    }
    out
}

/// `htmlentities($s, ENT_NOQUOTES, 'UTF-8')`: like [`htmlentities_compat`], double quotes left as they are
pub fn htmlentities_noquotes(s: &str) -> String {
    s.split('"').map(htmlentities_compat).collect::<Vec<_>>().join("\"")
}

/// Convert::raw2url()
pub fn raw2url(title: &str) -> String {
    use crate::view::parsers::filter_interface::FilterInterface;
    crate::view::parsers::url_segment_filter::URLSegmentFilter::default().filter(title)
}

use std::sync::OnceLock;

use regex::Regex;

use crate::php_serialize::PhpValue;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

/// Convert::raw2htmlatt()
pub fn raw2htmlatt(val: &str) -> String {
    raw2att(val)
}

/// Convert::raw2htmlname()
pub fn raw2htmlname(val: &str) -> String {
    raw2att(val)
}

/// Convert::raw2js()
pub fn raw2js(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for c in val.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\'' => out.push_str("\\'"),
            '<' => out.push_str("\\x3c"),
            '>' => out.push_str("\\x3e"),
            '&' => out.push_str("\\x26"),
            c => out.push(c),
        }
    }
    out
}

/// Convert::linkIfMatch($string, $protocols): a link to the string when it is a URL (Symfony Url +
/// NotBlank)
pub fn link_if_match(string: &str, protocols: &[&str]) -> String {
    if !string.is_empty() && symfony_url_is_valid(string, protocols) {
        return format!("<a style=\"white-space: nowrap\" href=\"{string}\">{string}</a>");
    }
    string.to_string()
}

/// Symfony UrlValidator::PATTERN (requireTld false, not relative) for the protocols
fn symfony_url_is_valid(value: &str, protocols: &[&str]) -> bool {
    let protocols: Vec<String> = protocols.iter().map(|p| regex::escape(p)).collect();
    let pattern = format!(
        r"(?ix)^
        ({})://
        ((?:[\pL\pN\-._~!$&'()*+,;=]|%[0-9A-Fa-f]{{2}})+(?::(?:[:\pL\pN\-._~!$&'()*+,;=]|%[0-9A-Fa-f]{{2}})*)?@)?
        (
            (?:
                (?:
                    (?:[\pL\pN\pS\pM\-_]+\.)+
                    (?:(?:xn--[a-z0-9-]+)|(?:[\pL\pN\pM]+))
                )
                |
                [a-z0-9\-_]+
            )\.?
            |
            \d{{1,3}}\.\d{{1,3}}\.\d{{1,3}}\.\d{{1,3}}
            |
            \[[0-9a-f:.]+\]
        )
        (:[0-9]+)?
        (?:/(?:[\pL\pN\pS\pM\-._~!$&'()*+,;=:@]|%[0-9A-Fa-f]{{2}})*)*
        (?:\?(?:[\pL\pN\-._~!$&'()*+,;=:@/?\[\]]|%[0-9A-Fa-f]{{2}})*)?
        (?:\#(?:[\pL\pN\-._~!$&'()*+,;=:@/?\#]|%[0-9A-Fa-f]{{2}})*)?
        $",
        protocols.join("|")
    );
    regex::Regex::new(&pattern).is_ok_and(|re| re.is_match(value))
}

/// the default `$protocols` of Convert::linkIfMatch()
pub const LINK_IF_MATCH_PROTOCOLS: &[&str] = &["file", "ftp", "http", "https", "imap", "nntp"];

/// Convert::xml2raw()
pub fn xml2raw(val: &str) -> String {
    if val.contains('<') {
        return html2raw(val, false, 0, None);
    }
    crate::view::dbfield::html_entity_decode(val)
}

/// The config of Convert::html2raw()
#[derive(Clone, Copy)]
pub struct Html2RawConfig {
    /// `PreserveLinks`: keep links instead of rewriting them as `text[url]` (default false).
    pub preserve_links: bool,
    /// `ReplaceBoldAsterisk`: render `<b>`/`<strong>` as `*text*` (default true).
    pub replace_bold_asterisk: bool,
    /// `CompressWhitespace`: collapse runs of whitespace (default true).
    pub compress_whitespace: bool,
    /// `ReplaceImagesWithAlt`: replace images with their alt text (default true).
    pub replace_images_with_alt: bool,
}

impl Default for Html2RawConfig {
    fn default() -> Self {
        Html2RawConfig { preserve_links: false, replace_bold_asterisk: true, compress_whitespace: true, replace_images_with_alt: true }
    }
}

/// Convert::html2raw()
pub fn html2raw(data: &str, preserve_links: bool, word_wrap: usize, config: Option<Html2RawConfig>) -> String {
    static STYLE: OnceLock<Regex> = OnceLock::new();
    static SCRIPT: OnceLock<Regex> = OnceLock::new();
    static BOLD: OnceLock<Regex> = OnceLock::new();
    static LINK1: OnceLock<Regex> = OnceLock::new();
    static LINK2: OnceLock<Regex> = OnceLock::new();
    static IMG1: OnceLock<Regex> = OnceLock::new();
    static IMG2: OnceLock<Regex> = OnceLock::new();
    static WS: OnceLock<Regex> = OnceLock::new();
    static H: OnceLock<Regex> = OnceLock::new();
    static P: OnceLock<Regex> = OnceLock::new();
    static DIV: OnceLock<Regex> = OnceLock::new();
    static NL3: OnceLock<Regex> = OnceLock::new();
    static BR: OnceLock<Regex> = OnceLock::new();
    static TR: OnceLock<Regex> = OnceLock::new();
    static TD: OnceLock<Regex> = OnceLock::new();
    static PEND: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    let config = config.unwrap_or_default();
    // PCRE `\s` is ASCII whitespace (space, \t, \n, \v, \f, \r)
    let mut data = re(&STYLE, r"(?is)<style([^A-Za-z0-9>][^>]*)?>.*?</style[^>]*>").replace_all(data, "").into_owned();
    data = re(&SCRIPT, r"(?is)<script([^A-Za-z0-9>][^>]*)?>.*?</script[^>]*>").replace_all(&data, "").into_owned();
    if config.replace_bold_asterisk {
        data = re(&BOLD, r"(?i)<(strong|b)( [^>]*)?>|</(strong|b)>").replace_all(&data, "*").into_owned();
    }
    if !preserve_links && !config.preserve_links {
        data = re(&LINK1, r#"(?i)<a[^>]*href(?-u:\s)*=(?-u:\s)*"([^"]*)">(.*?)</a>"#)
            .replace_all(&data, |c: &regex::Captures| format!("{}[{}]", html2raw(&c[2], false, 0, None), &c[1]))
            .into_owned();
        data = re(&LINK2, r"(?i)<a[^>]*href(?-u:\s)*=(?-u:\s)*([^ ]*)>(.*?)</a>")
            .replace_all(&data, |c: &regex::Captures| format!("{}[{}]", html2raw(&c[2], false, 0, None), &c[1]))
            .into_owned();
    }
    if config.replace_images_with_alt {
        data = re(&IMG1, r#"(?i)<img[^>]*alt *= *"([^"]*)"[^>]*>"#).replace_all(&data, " ${1} ").into_owned();
        data = re(&IMG2, r"(?i)<img[^>]*alt *= *([^ ]*)[^>]*>").replace_all(&data, " ${1} ").into_owned();
    }
    if config.compress_whitespace {
        data = re(&WS, r"(?-u:\s)+").replace_all(&data, " ").into_owned();
    }
    data = re(&H, r"(?-u:\s)*<[Hh][1-6]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "\n\n").into_owned();
    data = re(&P, r"(?-u:\s)*<[Pp]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "\n\n").into_owned();
    data = re(&DIV, r"(?-u:\s)*<[Dd][Ii][Vv]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "\n\n").into_owned();
    data = re(&NL3, r"\n\n\n+").replace_all(&data, "\n\n").into_owned();
    data = re(&BR, r"<[Bb][Rr]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "\n").into_owned();
    data = re(&TR, r"<[Tt][Rr]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "\n").into_owned();
    data = re(&TD, r"</[Tt][Dd]([^A-Za-z0-9>][^>]*)?> *").replace_all(&data, "    ").into_owned();
    data = re(&PEND, r"(?i)</p>").replace_all(&data, "\n\n").into_owned();
    data = crate::view::dbfield::html_entity_decode(&data);
    if !preserve_links && !config.preserve_links {
        data = re(&TAGS, r"</?[^>]*>").replace_all(&data, "").into_owned();
    } else {
        data = strip_tags_keep_links(&data);
    }
    if word_wrap > 0 {
        data = wordwrap(php_trim(&data), word_wrap);
    }
    php_trim(&data).to_string()
}

/// strip_tags($data, '<a>')
fn strip_tags_keep_links(s: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    re(&TAG, r"<(/?)([A-Za-z0-9!?-]*)[^>]*>")
        .replace_all(s, |c: &regex::Captures| if c[2].eq_ignore_ascii_case("a") { c[0].to_string() } else { String::new() })
        .into_owned()
}

/// trim() with PHP's default characters
fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// wordwrap($str, $width) with "\n" and no cutting of long words (PHP's single-character break path)
pub fn wordwrap(text: &str, width: usize) -> String {
    let mut b = text.as_bytes().to_vec();
    let (mut laststart, mut lastspace) = (0usize, 0usize);
    for current in 0..b.len() {
        if b[current] == b'\n' {
            laststart = current + 1;
            lastspace = current + 1;
        } else if b[current] == b' ' {
            if current - laststart >= width {
                b[current] = b'\n';
                laststart = current + 1;
            }
            lastspace = current;
        } else if current - laststart >= width && laststart != lastspace {
            b[lastspace] = b'\n';
            laststart = lastspace + 1;
        }
    }
    String::from_utf8(b).unwrap_or_default()
}

/// Convert::raw2mailto()
pub fn raw2mailto(data: &str) -> String {
    let mut out = String::with_capacity(data.len());
    for c in data.chars() {
        match c {
            '\n' => out.push_str("%0A"),
            '?' => out.push_str("%3F"),
            '=' => out.push_str("%3D"),
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '&' => out.push_str("%26"),
            '@' => out.push_str("%40"),
            '"' => out.push_str("%22"),
            '\'' => out.push_str("%27"),
            ';' => out.push_str("%3B"),
            c => out.push(c),
        }
    }
    out
}

/// Convert::nl2os(): every line break (`\R`) becomes `$nl` (PHP_EOL by default)
pub fn nl2os(data: &str, nl: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"\r\n|[\n\x0B\x0C\r\x{85}\x{2028}\x{2029}]").replace_all(data, regex::NoExpand(nl)).into_owned()
}

/// Convert::base64url_encode()
pub fn base64url_encode(val: &PhpValue) -> String {
    let b = crate::php_hash::base64_encode(val.json_encode().as_bytes());
    b.replace('+', "~").replace('/', "_").trim_end_matches('=').to_string()
}

/// Convert::base64url_decode()
pub fn base64url_decode(val: &str) -> Option<PhpValue> {
    // str_pad($s, strlen($s) % 4, '=') never pads: the target length is below the length
    let s = val.replace('~', "+").replace('_', "/");
    let bytes = base64_decode(&s);
    PhpValue::json_decode(&String::from_utf8_lossy(&bytes))
}

/// base64_decode() in non-strict mode: characters outside the alphabet are skipped
pub fn base64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// Convert::upperCamelToLowerCamel()
pub fn upper_camel_to_lower_camel(s: &str) -> String {
    static A: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    static C: OnceLock<Regex> = OnceLock::new();
    if let Some(m) = re(&A, r"(^[A-Z]{1,})([A-Z]{1})([a-z]+.*)").captures(s) {
        return format!("{}{}{}", m[1].to_lowercase(), &m[2], &m[3]);
    }
    if let Some(m) = re(&B, r"(^[A-Z]{1})([a-z]+.*)").captures(s) {
        return format!("{}{}", m[1].to_lowercase(), &m[2]);
    }
    if re(&C, r"^[A-Z]+$").is_match(s) {
        return s.to_lowercase();
    }
    s.to_string()
}

/// Convert::memstring2bytes()
pub fn memstring2bytes(mem: &str) -> i64 {
    let unit: String = mem.chars().filter(|c| "bkmgtpezyBKMGTPEZY".contains(*c)).collect();
    let size: String = mem.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    // empty($size): "" and "0"
    if size.is_empty() || size == "0" {
        return 0;
    }
    let n = crate::php_ops::float_cast_str(&size);
    if let Some(u) = unit.chars().next() {
        let pow = "bkmgtpezy".find(u.to_ascii_lowercase()).unwrap_or(0) as i32;
        return crate::php_ops::php_round(n * 1024f64.powi(pow), 0) as i64;
    }
    crate::php_ops::php_round(n, 0) as i64
}

/// Convert::bytes2memstring()
pub fn bytes2memstring(bytes: f64, decimal: i32) -> String {
    const SCALES: [&str; 9] = ["B", "K", "M", "G", "T", "P", "E", "Z", "Y"];
    let value = (bytes.ln() / 1024f64.ln()).floor();
    let mut scale = if value.is_finite() { value as i64 } else { 0 };
    if !(0..9).contains(&scale) {
        scale = 2;
    }
    let num = crate::php_ops::php_round(bytes / 1024f64.powi(scale as i32), decimal);
    format!("{}{}", crate::php_ops::float_to_string(num), SCALES[scale as usize])
}

/// Convert::raw2sql() (MySQLiConnector escapeString() / quoteString())
pub fn raw2sql(val: &str, quoted: bool) -> String {
    let e = crate::orm::connect::my_sql_schema_manager::escape(val);
    if quoted { format!("'{e}'") } else { e }
}

/// Convert::symbol2sql() (Database::escapeIdentifier())
pub fn symbol2sql(identifier: &str, separator: &str) -> String {
    let parts: Vec<&str> = if separator.is_empty() { vec![identifier] } else { identifier.split(separator).collect() };
    format!("\"{}\"", parts.join(&format!("\"{separator}\"")))
}

/// Convert::slashes()
pub fn slashes(path: &str, separator: &str, multiple: bool) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    if multiple {
        return re(&R, r"[/\\]+").replace_all(path, regex::NoExpand(separator)).into_owned();
    }
    path.replace(['/', '\\'], separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_like_php() {
        assert_eq!(raw2js("a\"b'c\n<&>\\"), "a\\\"b\\'c\\n\\x3c\\x26\\x3e\\\\");
        assert_eq!(upper_camel_to_lower_camel("URLSegment"), "urlSegment");
        assert_eq!(upper_camel_to_lower_camel("ID"), "id");
        assert_eq!(upper_camel_to_lower_camel("Title"), "title");
        assert_eq!(upper_camel_to_lower_camel("title"), "title");
        assert_eq!(memstring2bytes("128M"), 134217728);
        assert_eq!(memstring2bytes("1.5k"), 1536);
        assert_eq!(memstring2bytes("512"), 512);
        assert_eq!(bytes2memstring(134217728.0, 0), "128M");
        assert_eq!(bytes2memstring(1536.0, 1), "1.5K");
        assert_eq!(bytes2memstring(0.0, 0), "0B");
        assert_eq!(raw2mailto("a b?c=d&e@f"), "a%20b%3Fc%3Dd%26e%40f");
        assert_eq!(nl2os("a\r\nb\rc\nd", "\n"), "a\nb\nc\nd");
        assert_eq!(symbol2sql("SiteTree.Title", "."), "\"SiteTree\".\"Title\"");
        assert_eq!(raw2sql("O'Neil\n", true), "'O\\'Neil\\n'");
        assert_eq!(slashes("a//b\\\\c", "/", true), "a/b/c");
        assert_eq!(base64url_encode(&PhpValue::assoc(vec![("a", PhpValue::str("x/y?"))])), "eyJhIjoieFwveT8ifQ");
        assert_eq!(base64url_decode("eyJhIjoieFwveT8ifQ").map(|v| v.json_encode()).as_deref(), Some("{\"a\":\"x\\/y?\"}"));
        assert_eq!(
            html2raw("<style>x</style><h1>Title</h1><p>Some <strong>bold</strong> &amp; <a href=\"http://x.y\">link</a></p><br>end<img alt=\"pic\" src=\"a\">", false, 0, None),
            "Title\n\nSome *bold* & link[http://x.y]\n\n\nend pic"
        );
        assert_eq!(wordwrap("The quick brown fox", 10), "The quick\nbrown fox");
        assert_eq!(html2raw("<p>a <a href=\"/x\">b</a> <em>c</em></p>", true, 0, None), "a <a href=\"/x\">b</a> c");
        assert_eq!(html2raw("Long text here that should be wrapped nicely ok", false, 12, None), "Long text\nhere that\nshould be\nwrapped\nnicely ok");
        assert_eq!(upper_camel_to_lower_camel("ABCdef\nGhi"), "abCdef");
    }
}

#[cfg(test)]
mod link_if_match_tests {
    use super::*;

    #[test]
    fn links_urls_like_php() {
        // PHP 8.5 Convert::linkIfMatch()
        let l = |s: &str| link_if_match(s, LINK_IF_MATCH_PROTOCOLS);
        assert_eq!(l("https://example.com/a?b=1"), r#"<a style="white-space: nowrap" href="https://example.com/a?b=1">https://example.com/a?b=1</a>"#);
        assert_eq!(l("ftp://h/x"), r#"<a style="white-space: nowrap" href="ftp://h/x">ftp://h/x</a>"#);
        assert_eq!(l("not a url"), "not a url");
        assert_eq!(l(""), "");
        assert_eq!(l("mailto:a@b.c"), "mailto:a@b.c");
        assert_eq!(l("//example.com"), "//example.com");
        assert_eq!(link_if_match("ftp://h/x", &["http"]), "ftp://h/x");
        assert_eq!(l("http://localhost"), r#"<a style="white-space: nowrap" href="http://localhost">http://localhost</a>"#);
        assert_eq!(l("http://a b.com"), "http://a b.com");
    }
}
