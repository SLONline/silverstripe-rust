//! SilverStripe\Control\CLIRequestBuilder – the HTTP request of `sake navigate <path> [get-vars…]`

use super::request::HttpRequest;

/// `SilverStripe\Control\CLIRequestBuilder`: builds the HTTPRequest of a CLI (sake) invocation.
pub struct CLIRequestBuilder;

impl CLIRequestBuilder {
    /// createFromInput(): `argv` = ['sake', path, ...get-vars] through cleanEnvironment() and
    /// createFromVariables(). `base_url` is SS_BASE_URL (its host and scheme), `host` the fallback host.
    pub fn create_from_input(path: &str, get_vars: &[String], base_url: Option<&str>, host: &str) -> HttpRequest {
        // cleanEnvironment(): the default $_SERVER of the CLI
        let server: Vec<(String, String)> = [
            ("Accept", "text/plain;q=0.5"),
            ("Accept-Language", "*;q=0.5"),
            ("Accept-Encoding", ""),
            ("Accept-Charset", "ISO-8859-1;q=0.5"),
            ("User-Agent", "CLI"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        // the arguments after the path: `key=val` (`--key=val`, `a=1&b=2`) are GET vars, others `args[]`
        let mut query: Vec<String> = vec![];
        for arg in get_vars {
            if arg.contains('=') {
                query.push(arg.strip_prefix("--").unwrap_or(arg).to_string());
            } else {
                query.push(format!("args%5B%5D={}", super::urlencode(arg)));
            }
        }
        // `url` GET parameter: argv[1], set after the arguments
        query.push(format!("url={}", super::urlencode(path)));
        // REQUEST_URI = argv[1]: parse_url() path after collapsing leading slashes
        let collapsed = if path.starts_with("//") { format!("/{}", path.trim_start_matches('/')) } else { path.to_string() };
        let url_path = collapsed.split(['?', '#']).next().unwrap_or("");
        let path = format!("/{}", url_path.trim_start_matches('/'));
        // createFromVariables(): SS_BASE_URL's host
        let host = base_url
            .and_then(|u| u.split("://").nth(1))
            .map(|h| h.split('/').next().unwrap_or("").to_string())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| host.to_string());
        let mut headers = server;
        headers.push(("Host".into(), host.clone()));
        HttpRequest {
            method: "GET".into(),
            path,
            query: Some(query.join("&")),
            host,
            headers,
            body: vec![],
            ip: "127.0.0.1".into(),
            scheme: String::new(),
        }
    }
}
