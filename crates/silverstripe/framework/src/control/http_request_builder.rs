//! `SilverStripe\Control\HTTPRequestBuilder` – the HTTPRequest of the superglobals. The server's
//! raw request (control/request.rs) stands in for `$_SERVER`, `$_GET`, `$_POST`, `$_FILES`,
//! `$_COOKIE` and `php://input`.

use super::director::Director;
use super::http_request::HTTPRequest;
use super::request::HttpRequest;
use crate::php_ops::{parse_str_pairs, parse_url};
use crate::php_serialize::PhpValue;

/// The superglobals of a request (Environment::getVariables())
pub struct Variables {
    /// `$_SERVER` (in order)
    pub server: Vec<(String, String)>,
    /// `$_GET`.
    pub get: PhpValue,
    /// `$_POST`.
    pub post: PhpValue,
    /// `$_FILES`.
    pub files: PhpValue,
    /// `$_COOKIE`.
    pub cookie: PhpValue,
    /// `$_REQUEST`.
    pub request: PhpValue,
}

fn server<'a>(server: &'a [(String, String)], key: &str) -> Option<&'a str> {
    server.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// `SilverStripe\Control\HTTPRequestBuilder` (static API).
pub struct HTTPRequestBuilder;

impl HTTPRequestBuilder {
    /// createFromEnvironment(): the raw request as PHP's superglobals
    pub fn create_from_environment(raw: &HttpRequest) -> HTTPRequest {
        let variables = Self::clean_environment(Self::variables_of(raw));
        Self::create_from_variables(&variables, Some(raw.body.clone()), None)
    }

    /// What PHP puts in the superglobals for a request
    pub fn variables_of(raw: &HttpRequest) -> Variables {
        let mut server = vec![];
        for (k, v) in &raw.headers {
            let key = k.to_ascii_uppercase().replace('-', "_");
            match key.as_str() {
                // CGI puts these two without the HTTP_ prefix
                "CONTENT_TYPE" | "CONTENT_LENGTH" => server.push((key, v.clone())),
                _ => server.push((format!("HTTP_{key}"), v.clone())),
            }
        }
        let uri = match &raw.query {
            Some(q) => format!("{}?{q}", raw.path),
            None => raw.path.clone(),
        };
        server.push(("REQUEST_URI".into(), uri));
        server.push(("REQUEST_METHOD".into(), raw.method.to_uppercase()));
        if raw.scheme() == "https" {
            server.push(("HTTPS".into(), "on".into()));
        }
        if !raw.ip.is_empty() {
            server.push(("REMOTE_ADDR".into(), raw.ip.clone()));
        }
        let (post, files) = Self::post_and_files(raw);
        let cookie_headers: Vec<&str> = raw.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")).map(|(_, v)| v.as_str()).collect();
        let cookie = parse_str_pairs(&super::cookie_jar::CookieJar::cookies_from_header(&cookie_headers));
        Variables { server, get: raw.get_vars_array(), post, files, cookie, request: PhpValue::arr() }
    }

    /// `$_POST` and `$_FILES` of a POST body (multipart parts with a file name are files)
    fn post_and_files(raw: &HttpRequest) -> (PhpValue, PhpValue) {
        let parts = raw.multipart_parts();
        if parts.is_empty() || !raw.is_post() {
            return (raw.post_vars_array(), PhpValue::arr());
        }
        let mut post = vec![];
        let mut files = vec![];
        for p in parts {
            match &p.filename {
                None => post.push((p.name.clone(), String::from_utf8_lossy(&p.data).into_owned())),
                Some(filename) => {
                    // $_FILES['a']['name'] for `a`, $_FILES['a']['name'][0] for `a[0]`
                    let (base, rest) = match p.name.find('[') {
                        Some(i) => (&p.name[..i], &p.name[i..]),
                        None => (p.name.as_str(), ""),
                    };
                    let error = if filename.is_empty() { 4 } else { 0 };
                    let name = filename.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                    let size = if error == 0 { p.data.len() } else { 0 };
                    for (field, value) in [
                        ("name", name),
                        ("full_path", filename.clone()),
                        ("type", p.content_type.clone().unwrap_or_default()),
                        ("tmp_name", String::new()),
                        ("error", error.to_string()),
                        ("size", size.to_string()),
                    ] {
                        files.push((format!("{base}[{field}]{rest}"), value));
                    }
                }
            }
        }
        (parse_str_pairs(&post), parse_str_pairs(&files))
    }

    /// createFromVariables(array $variables, $input, $url = null)
    pub fn create_from_variables(variables: &Variables, input: Option<Vec<u8>>, url: Option<&str>) -> HTTPRequest {
        let url = match url {
            Some(u) => u.to_string(),
            None => {
                let request_uri = server(&variables.server, "REQUEST_URI").unwrap_or("");
                // Remove query parameters (they're retained separately through $_GET)
                let request_uri = if request_uri.starts_with("//") { format!("/{}", request_uri.trim_start_matches('/')) } else { request_uri.to_string() };
                let url = parse_url(&request_uri).and_then(|p| p.path).unwrap_or_default();
                // Remove base folders from the URL if webroot is hosted in a subfolder
                let base = Director::base_url_constant();
                if url.to_lowercase().starts_with(&base.to_lowercase()) { url[base.len()..].to_string() } else { url }
            }
        };
        let mut request = HTTPRequest::new(
            server(&variables.server, "REQUEST_METHOD").unwrap_or(""),
            &url,
            variables.get.clone(),
            variables.post.clone(),
            input,
        );
        if server(&variables.server, "HTTPS").is_some_and(|h| !h.is_empty() && h != "0" && h != "off") || server(&variables.server, "SSL").is_some() {
            request.set_scheme("https");
        }
        if let Some(ip) = server(&variables.server, "REMOTE_ADDR").filter(|ip| !ip.is_empty() && *ip != "0") {
            let _ = request.set_ip(ip);
        }
        for (header, value) in Self::extract_request_headers(&variables.server) {
            request.add_header(&header, &value);
        }
        request
    }

    /// extractRequestHeaders(array $server)
    pub fn extract_request_headers(server_vars: &[(String, String)]) -> Vec<(String, String)> {
        let mut headers: Vec<(String, String)> = vec![];
        let put = |headers: &mut Vec<(String, String)>, k: &str, v: &str| match headers.iter_mut().find(|(h, _)| h == k) {
            Some(h) => h.1 = v.to_string(),
            None => headers.push((k.to_string(), v.to_string())),
        };
        for (key, value) in server_vars {
            if let Some(key) = key.strip_prefix("HTTP_") {
                let key = key.replace('_', " ").to_lowercase();
                put(&mut headers, &ucwords(&key).replace(' ', "-"), value);
            }
        }
        if let Some(v) = server(server_vars, "CONTENT_TYPE") {
            put(&mut headers, "Content-Type", v);
        }
        if let Some(v) = server(server_vars, "CONTENT_LENGTH") {
            put(&mut headers, "Content-Length", v);
        }
        // Enable HTTP Basic authentication workaround for PHP running in CGI mode with Apache
        let auth_header = match headers.iter().find(|(k, _)| k == "Authorization") {
            Some((_, v)) => Some(v.clone()),
            None => server(server_vars, "REDIRECT_HTTP_AUTHORIZATION").map(str::to_string),
        };
        if let (Some(user), Some(pw)) = (server(server_vars, "PHP_AUTH_USER"), server(server_vars, "PHP_AUTH_PW")) {
            put(&mut headers, "PHP_AUTH_USER", user);
            put(&mut headers, "PHP_AUTH_PW", pw);
        } else if let Some(token) = auth_header.filter(|a| !a.is_empty() && a != "0").and_then(|a| {
            crate::php_regex::php_regex(r"/Basic\s+(?<token>.*)$/i").and_then(|re| re.captures(&a).map(|c| c["token"].to_string()))
        }) {
            let decoded = crate::core::convert::base64_decode(&token);
            let decoded = String::from_utf8_lossy(&decoded).into_owned();
            let mut parts = decoded.split(':');
            put(&mut headers, "PHP_AUTH_USER", parts.next().unwrap_or(""));
            put(&mut headers, "PHP_AUTH_PW", parts.next().unwrap_or(""));
        }
        headers
    }

    /// cleanEnvironment(array $variables): `$_FILES` merged into `$_POST`, `$_REQUEST` built
    pub fn clean_environment(mut variables: Variables) -> Variables {
        variables.post = variables.post.merge(&variables.files);
        variables.request = variables.get.merge(&variables.post).merge(&variables.cookie);
        variables
    }
}

/// ucwords() with the default delimiters (space, tab, CR, LF, form feed, vertical tab)
fn ucwords(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = true;
    for c in s.chars() {
        out.push(if up { c.to_ascii_uppercase() } else { c });
        up = matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{0C}' | '\u{0B}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_raw_request() {
        let raw = HttpRequest {
            method: "post".into(),
            path: "//about-us/team".into(),
            query: Some("a=1&b[]=2".into()),
            host: "e.test".into(),
            headers: vec![
                ("Host".into(), "e.test".into()),
                ("X-Requested-With".into(), "XMLHttpRequest".into()),
                ("Content-Type".into(), "application/x-www-form-urlencoded".into()),
                ("Authorization".into(), "Basic dXNlcjpwYXNz".into()),
                ("Cookie".into(), "c=1".into()),
            ],
            body: b"x=1&a=2".to_vec(),
            ip: "10.0.0.1".into(),
            scheme: "https".into(),
        };
        let r = HTTPRequestBuilder::create_from_environment(&raw);
        assert_eq!(r.get_url(false), "about-us/team");
        assert_eq!(r.http_method(), "POST");
        assert_eq!(r.get_scheme(), "https");
        assert_eq!(r.get_ip(), Some("10.0.0.1"));
        assert!(r.is_ajax());
        assert_eq!(r.get_header("php_auth_user"), Some("user"));
        assert_eq!(r.get_header("php_auth_pw"), Some("pass"));
        assert_eq!(r.get_header("content-type"), Some("application/x-www-form-urlencoded"));
        assert_eq!(r.post_var("x").map(|v| v.to_php_string()), Some("1".to_string()));
        assert_eq!(r.request_var("a").map(|v| v.to_php_string()), Some("2".to_string()));
    }
}
