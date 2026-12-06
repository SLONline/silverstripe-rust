//! `Embed\Http` – requests, responses and the Crawler. SilverStripe gives the Crawler a Guzzle
//! client (`_config/oembed.yml`), whose PSR-18 sendRequest() follows no redirects and turns no
//! status into an error; the UrlPolicy is checked before every request.

pub mod crawler;
pub mod ip_classifier;
pub mod uri;
pub mod url_policy;

use std::fmt;

use uri::Uri;

/// A PSR-7 request
#[derive(Clone, Debug)]
pub struct Request {
    /// The HTTP method.
    pub method: String,
    /// The URI.
    pub uri: Uri,
    /// header names as given, in order
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// A request without headers.
    pub fn new(method: &str, uri: Uri) -> Request {
        Request { method: method.to_string(), uri, headers: vec![] }
    }

    /// withHeader(): replaces the header (case-insensitive name)
    pub fn with_header(mut self, name: &str, value: &str) -> Request {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// `getUri()`.
    pub fn get_uri(&self) -> &Uri {
        &self.uri
    }
}

/// A PSR-7 response
#[derive(Clone, Debug, Default)]
pub struct Response {
    /// The status code.
    pub status: u16,
    /// lowercase names
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Response {
    /// hasHeader()
    pub fn has_header(&self, name: &str) -> bool {
        self.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
    }

    /// getHeader()
    pub fn get_header(&self, name: &str) -> Vec<&str> {
        self.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect()
    }

    /// getHeaderLine()
    pub fn get_header_line(&self, name: &str) -> String {
        self.get_header(name).join(", ")
    }

    /// (string) getBody()
    pub fn body_string(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// The exceptions of a request
#[derive(Clone, Debug, PartialEq)]
pub enum HttpError {
    /// Embed\Http\NetworkException (e.g. the UrlPolicy cannot resolve the host)
    Network(String),
    /// Embed\Http\RequestException
    Request(String),
    /// Embed\Http\BlockedRequestException (an InvalidArgumentException)
    Blocked {
        /// The exception message.
        message: String,
        /// getReason(): `scheme`, `host`, `non_public_address`, `port` or `redirect`.
        reason: String,
    },
    /// another client's exception (Guzzle's ConnectException …): nothing in Embed catches it
    Client {
        /// The exception class.
        class: String,
        /// The exception message.
        message: String,
    },
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::Network(m) | HttpError::Request(m) => f.write_str(m),
            HttpError::Blocked { message, .. } => f.write_str(message),
            HttpError::Client { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for HttpError {}

/// Psr\Http\Client\ClientInterface
pub trait Client {
    /// `sendRequest($request)`.
    fn send_request(&self, request: &Request) -> Result<Response, HttpError>;
}

/// `GuzzleHttp\Client::sendRequest()`: one request, no redirects, every status is a response
pub struct GuzzleClient {
    agent: ureq::Agent,
}

impl Default for GuzzleClient {
    fn default() -> Self {
        GuzzleClient::new()
    }
}

impl GuzzleClient {
    /// A client without redirects, with connect and total timeouts.
    pub fn new() -> GuzzleClient {
        // Guzzle has no timeouts by default; the server should not wait forever
        let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(std::time::Duration::from_secs(30)).timeout(std::time::Duration::from_secs(120)).build();
        GuzzleClient { agent }
    }
}

impl Client for GuzzleClient {
    fn send_request(&self, request: &Request) -> Result<Response, HttpError> {
        let url = request.uri.to_string();
        let mut req = self.agent.request(&request.method, &url);
        for (n, v) in &request.headers {
            req = req.set(n, v);
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => {
                return Err(HttpError::Client {
                    class: "GuzzleHttp\\Exception\\ConnectException".into(),
                    message: format!("{t} for {url}"),
                });
            }
        };
        let status = resp.status();
        let headers = resp.headers_names().into_iter().flat_map(|n| resp.all(&n).into_iter().map(move |v| (n.to_ascii_lowercase(), v.to_string())).collect::<Vec<_>>()).collect();
        let mut body = vec![];
        use std::io::Read;
        let _ = resp.into_reader().take(64 * 1024 * 1024).read_to_end(&mut body);
        Ok(Response { status, headers, body })
    }
}
