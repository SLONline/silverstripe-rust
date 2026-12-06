//! `Embed\Http\Crawler` – creates the requests (with the default headers) and URIs, and sends the
//! requests through its client after the UrlPolicy has accepted them

use super::uri::{MalformedUri, Uri};
use super::url_policy::UrlPolicy;
use super::{Client, GuzzleClient, HttpError, Request, Response};

/// `Embed\Http\Crawler`.
pub struct Crawler {
    client: Box<dyn Client>,
    url_policy: UrlPolicy,
    default_headers: Vec<(String, String)>,
}

impl Default for Crawler {
    fn default() -> Self {
        Crawler::new(Box::new(GuzzleClient::new()))
    }
}

impl Crawler {
    /// __construct($client): a client other than CurlClient gets UrlPolicy::default()
    pub fn new(client: Box<dyn Client>) -> Crawler {
        Crawler {
            client,
            url_policy: UrlPolicy::default_policy(),
            default_headers: vec![
                ("User-Agent".into(), "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:73.0) Gecko/20100101 Firefox/73.0".into()),
                ("Cache-Control".into(), "max-age=0".into()),
            ],
        }
    }

    /// `setUrlPolicy()`.
    pub fn set_url_policy(&mut self, url_policy: UrlPolicy) {
        self.url_policy = url_policy;
    }

    /// `getUrlPolicy()`.
    pub fn get_url_policy(&self) -> &UrlPolicy {
        &self.url_policy
    }

    /// addDefaultHeaders(): the given headers win
    pub fn add_default_headers(&mut self, headers: &[(&str, &str)]) {
        let mut merged: Vec<(String, String)> = headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        for (n, v) in &self.default_headers {
            if !merged.iter().any(|(m, _)| m == n) {
                merged.push((n.clone(), v.clone()));
            }
        }
        self.default_headers = merged;
    }

    /// createRequest($method, $uri)
    pub fn create_request(&self, method: &str, uri: Uri) -> Request {
        let mut request = Request::new(method, uri);
        for (n, v) in &self.default_headers {
            request = request.with_header(n, v);
        }
        request
    }

    /// createUri($uri)
    pub fn create_uri(&self, uri: &str) -> Result<Uri, MalformedUri> {
        Uri::parse(uri)
    }

    /// sendRequest(): validateCustomClient(), then the client
    pub fn send_request(&self, request: &Request) -> Result<Response, HttpError> {
        self.url_policy.validate(request)?;
        self.client.send_request(request)
    }

    /// getResponseUri(): the Content-Location header
    pub fn get_response_uri(&self, response: &Response) -> Option<Uri> {
        let location = response.get_header_line("Content-Location");
        if location.is_empty() {
            return None;
        }
        self.create_uri(&location).ok()
    }
}
