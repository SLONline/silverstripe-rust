//! Control: HTTPRequest/Director/Controller helpers.

pub mod cli_request_builder;
pub mod content_negotiator;
pub mod controller;
pub mod cookie;
pub mod cookie_backend;
pub mod cookie_jar;
pub mod director;
pub mod email;
pub mod http;
pub mod http_mime_types;
pub mod has_request_handler;
pub mod http_request;
pub mod http_request_builder;
pub mod http_response;
pub mod http_response_exception;
pub mod http_stream_response;
pub mod nested_controller;
pub mod null_http_request;
pub mod poly_command_controller;
pub mod middleware;
pub mod pjax_response_negotiator;
pub mod rate_limit;
pub mod request;
pub mod request_handler;
pub mod rss;
pub mod http_application;
pub mod http_cache_control_middleware;
pub mod session;
pub mod session_handler;
pub mod simple_resource_url_generator;

/// internal header: the status line's reason phrase (HTTPResponse::setStatusDescription()),
/// taken off by the server
pub const REASON_PHRASE_HEADER: &str = "x-ss-reason-phrase";

/// HTTPResponse::$status_codes
pub const STATUS_CODES: &[(u16, &str)] = &[
    (100, "Continue"),
    (101, "Switching Protocols"),
    (102, "Processing"),
    (103, "Early Hints"),
    (200, "OK"),
    (201, "Created"),
    (202, "Accepted"),
    (203, "Non-Authoritative Information"),
    (204, "No Content"),
    (205, "Reset Content"),
    (206, "Partial Content"),
    (207, "Multi-Status"),
    (208, "Already Reported"),
    (226, "IM Used"),
    (301, "Moved Permanently"),
    (302, "Found"),
    (303, "See Other"),
    (304, "Not Modified"),
    (305, "Use Proxy"),
    (307, "Temporary Redirect"),
    (308, "Permanent Redirect"),
    (400, "Bad Request"),
    (401, "Unauthorized"),
    (402, "Payment Required"),
    (403, "Forbidden"),
    (404, "Not Found"),
    (405, "Method Not Allowed"),
    (406, "Not Acceptable"),
    (407, "Proxy Authentication Required"),
    (408, "Request Timeout"),
    (409, "Conflict"),
    (410, "Gone"),
    (411, "Length Required"),
    (412, "Precondition Failed"),
    (413, "Request Entity Too Large"),
    (414, "Request-URI Too Long"),
    (415, "Unsupported Media Type"),
    (416, "Request Range Not Satisfiable"),
    (417, "Expectation Failed"),
    (418, "I'm a Teapot"),
    (421, "Misdirected Request"),
    (422, "Unprocessable Entity"),
    (423, "Locked"),
    (424, "Failed Dependency"),
    (426, "Upgrade Required"),
    (428, "Precondition Required"),
    (429, "Too Many Requests"),
    (431, "Request Header Fields Too Large"),
    (451, "Unavailable For Legal Reasons"),
    (500, "Internal Server Error"),
    (501, "Not Implemented"),
    (502, "Bad Gateway"),
    (503, "Service Unavailable"),
    (504, "Gateway Timeout"),
    (505, "HTTP Version Not Supported"),
    (506, "Variant Also Negotiates"),
    (507, "Unsufficient Storage"),
    (508, "Loop Detected"),
    (510, "Not Extended"),
    (511, "Network Authentication Required"),
];

/// the reason phrase of a recognised status code (HTTPResponse::setStatusCode() throws an
/// InvalidArgumentException for any other)
pub fn status_description(code: i64) -> Option<&'static str> {
    STATUS_CODES.iter().find(|(c, _)| i64::from(*c) == code).map(|(_, d)| *d)
}

/// HTTPResponse
pub struct Response {
    /// HTTP status code.
    pub status: u16,
    /// Response headers (name, value), in order.
    pub headers: Vec<(&'static str, String)>,
    /// Response body.
    pub body: String,
}

impl Response {
    /// The value of the first header named `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Director::is_site_url()
pub fn is_site_url(url: &str, host: &str) -> bool {
    if let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")).or_else(|| url.strip_prefix("//")) {
        let h = rest.split(['/', '?', '#']).next().unwrap_or("");
        if h.contains('@') {
            return false;
        }
        return h.eq_ignore_ascii_case(host);
    }
    // Director::is_relative_url(): no scheme
    !url.contains(':') || url.find(':') > url.find(['/', '?', '#'])
}

/// Director::absoluteURL() for redirects (`/` -> base without trailing slash)
pub fn absolute_redirect(base: &str, url: &str) -> String {
    if url == "/" || url.is_empty() {
        return base.to_string();
    }
    absolute_url(base, url)
}

/// Request information available to templates (Director / HTTPRequest).
#[derive(Clone, Debug)]
pub struct RequestContext {
    /// URL scheme (`http` / `https`).
    pub scheme: String,
    /// Host (with port, if any).
    pub host: String,
    /// HTTPRequest::getURL() – path without leading slash, after RootURLController rewrite
    pub url: String,
    /// The raw query string (without `?`), if any.
    pub query: Option<String>,
}

impl RequestContext {
    /// Director::absoluteBaseURL() (no trailing slash)
    pub fn absolute_base_url(&self) -> String {
        format!("{}://{}", self.scheme, self.host)
    }

    /// Director::baseURL()
    pub fn base_url(&self) -> &'static str {
        "/"
    }

    /// HTTPRequest::getURL(true) – GET vars re-encoded with http_build_query()
    pub fn url_with_query(&self) -> String {
        let vars = crate::php_ops::parse_str_pairs(&parse_query_pairs(self.query.as_deref().unwrap_or("")));
        let q = http_build_query(&vars);
        if q.is_empty() { self.url.clone() } else { format!("{}?{}", self.url, q) }
    }
}

/// Controller::normaliseTrailingSlash() with add_trailing_slash = false
pub fn normalise_trailing_slash(url: &str) -> String {
    let split = url.find(['?', '#']).unwrap_or(url.len());
    let (path, rest) = url.split_at(split);
    let trimmed = path.trim_end_matches('/');
    let path = if trimmed.is_empty() && path.starts_with('/') { "/" } else { trimmed };
    format!("{path}{rest}")
}

/// Controller::join_links()
pub fn join_links(parts: &[&str]) -> String {
    join_links_with(parts, normalise_trailing_slash)
}

/// Controller::normaliseTrailingSlash() 1:1 – external URLs and files (path with an extension)
/// are left alone; `host` is Director::host().
pub fn normalise_trailing_slash_site(url: &str, host: &str) -> String {
    if !is_site_url(url, host) {
        return url.to_string();
    }
    let (rest, fragment) = match url.split_once('#') {
        Some((u, f)) => (u, Some(f)),
        None => (url, None),
    };
    let (path, query) = match rest.split_once('?') {
        Some((u, q)) => (u, Some(q)),
        None => (rest, None),
    };
    let mut path = path.to_string();
    // pathinfo(Director::makeRelative($url), PATHINFO_EXTENSION)
    if path_extension(&make_relative(&path)).is_empty() {
        path = path.trim_end_matches('/').to_string();
        if path.is_empty() {
            path = "/".into();
        }
    }
    if let Some(q) = query.filter(|q| !q.is_empty() && *q != "0") {
        path.push('?');
        path.push_str(q);
    }
    if let Some(f) = fragment.filter(|f| !f.is_empty() && *f != "0") {
        path.push('#');
        path.push_str(f);
    }
    path
}

/// Director::makeRelative() for URLs (base URL `/`; filesystem folders never match a URL)
pub fn make_relative(url: &str) -> String {
    use std::sync::OnceLock;
    static SLASHES: OnceLock<regex::Regex> = OnceLock::new();
    static HOST: OnceLock<regex::Regex> = OnceLock::new();
    let re = SLASHES.get_or_init(|| regex::Regex::new(r"([^:])//").unwrap());
    let mut url = re.replace_all(url.trim(), "${1}/").into_owned();
    let re = HOST.get_or_init(|| regex::Regex::new(r"(?is)^(https?:)?//([^/?#]*)(([/?#].*)?)$").unwrap());
    if let Some(c) = re.captures(&url) {
        url = c.get(3).map_or("", |m| m.as_str()).to_string();
    }
    if url.trim_matches(['\\', '/']).is_empty() {
        return String::new();
    }
    if url.starts_with('/') {
        return url[1..].trim_start_matches(['\\', '/']).to_string();
    }
    url
}

/// pathinfo($path, PATHINFO_EXTENSION)
fn path_extension(path: &str) -> &str {
    let base = path.trim_end_matches('/');
    let base = base.rsplit('/').next().unwrap_or("");
    base.rfind('.').map_or("", |i| &base[i + 1..])
}

/// Controller::join_links() with the given normaliseTrailingSlash()
pub fn join_links_with(parts: &[&str], normalise: impl Fn(&str) -> String) -> String {
    let mut result = String::new();
    let mut queryargs: Vec<(String, String)> = vec![];
    let mut fragment: Option<String> = None;
    for p in parts {
        let mut arg = p.to_string();
        if let Some((a, f)) = arg.clone().split_once('#') {
            arg = a.to_string();
            fragment = Some(f.to_string());
        }
        if let Some((a, q)) = arg.clone().split_once('?') {
            arg = a.to_string();
            for (k, v) in parse_query(q) {
                match queryargs.iter_mut().find(|(ek, _)| *ek == k) {
                    Some(e) => e.1 = v,
                    None => queryargs.push((k, v)),
                }
            }
        }
        if !arg.is_empty() {
            if !result.is_empty() && !result.ends_with('/') && !arg.starts_with('/') {
                result.push('/');
                result.push_str(&arg);
            } else if result.ends_with('/') && arg.starts_with('/') {
                result.push_str(arg.trim_start_matches('/'));
            } else {
                result.push_str(&arg);
            }
        }
    }
    let mut result = normalise(&result);
    if !queryargs.is_empty() {
        result.push('?');
        result.push_str(&build_query(&queryargs));
    }
    if let Some(f) = fragment.filter(|f| !f.is_empty()) {
        result.push('#');
        result.push_str(&f);
    }
    result
}

/// Director::absoluteURL() for links produced by the CMS
pub fn absolute_url(absolute_base: &str, url: &str) -> String {
    if url.contains("://") || url.starts_with("//") {
        url.to_string()
    } else if let Some(rest) = url.strip_prefix('/') {
        format!("{absolute_base}/{rest}")
    } else {
        format!("{absolute_base}/{url}")
    }
}

/// PHP urlencode()
pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// PHP urldecode()
pub fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// PHP rawurldecode(): `%XX` sequences only (a `+` stays)
pub fn rawurldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("00"), 16).unwrap_or(0));
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// parse_str() – flat keys only; later keys win like PHP
/// the raw `name=value` pairs of a query string in order, repeated names kept (`a[]=1&a[]=2`)
pub fn parse_query_pairs(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            (urldecode(k), urldecode(v))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Parses a query string into URL-decoded (key, value) pairs; empty keys are skipped and a repeated key keeps its first position with the last value.
pub fn parse_query(q: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for part in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        let (k, v) = (urldecode(k), urldecode(v));
        if k.is_empty() {
            continue;
        }
        if let Some(e) = out.iter_mut().find(|(ek, _)| *ek == k) {
            e.1 = v;
        } else {
            out.push((k, v));
        }
    }
    out
}

/// rawurlencode()
pub fn rawurlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// http_build_query() of a (nested) array: `a[0]=x` names for the nested values
pub fn http_build_query(vars: &crate::php_serialize::PhpValue) -> String {
    use crate::php_serialize::{Key, PhpValue};
    fn walk(prefix: &str, v: &PhpValue, out: &mut Vec<String>) {
        match v {
            PhpValue::Array(items) => {
                for (k, v) in items {
                    let k = match k {
                        Key::Int(i) => i.to_string(),
                        Key::Str(s) => s.clone(),
                    };
                    let name = if prefix.is_empty() { k } else { format!("{prefix}[{k}]") };
                    walk(&name, v, out);
                }
            }
            // null values are skipped
            PhpValue::Null => {}
            PhpValue::Bool(b) => out.push(format!("{}={}", urlencode(prefix), u8::from(*b))),
            other => out.push(format!("{}={}", urlencode(prefix), urlencode(&other.to_php_string()))),
        }
    }
    let mut out = vec![];
    walk("", vars, &mut out);
    out.join("&")
}

/// http_build_query()
pub fn build_query(vars: &[(String, String)]) -> String {
    vars.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect::<Vec<_>>().join("&")
}
