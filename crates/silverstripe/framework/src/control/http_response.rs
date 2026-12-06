//! `SilverStripe\Control\HTTPResponse` – a response of the application: status, headers (lower
//! case names, in order) and body. output() hands it to the server as a `Response`.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use super::{Response, REASON_PHRASE_HEADER, STATUS_CODES};
use crate::core::convert::{raw2htmlatt, raw2js};

/// HTTPResponse::$redirect_codes
pub const REDIRECT_CODES: [u16; 7] = [301, 302, 303, 304, 305, 307, 308];

#[derive(Clone, Debug, PartialEq)]
/// `SilverStripe\Control\HTTPResponse`: status, headers and body.
pub struct HTTPResponse {
    protocol_version: String,
    status_code: u16,
    status_description: String,
    /// lower-cased name => value
    headers: Vec<(String, String)>,
    /// null or a string
    body: Option<String>,
}

impl Default for HTTPResponse {
    fn default() -> HTTPResponse {
        HTTPResponse {
            protocol_version: "1.0".into(),
            status_code: 200,
            status_description: "OK".into(),
            headers: vec![("content-type".into(), "text/html; charset=utf-8".into())],
            body: None,
        }
    }
}

/// the description of a status code in HTTPResponse::$status_codes
fn status_codes(code: u16) -> Option<&'static str> {
    STATUS_CODES.iter().find(|(c, _)| *c == code).map(|(_, d)| *d)
}

impl HTTPResponse {
    /// __construct($body = null, $statusCode = null, $statusDescription = null, $protocolVersion = null)
    /// (`SERVER_PROTOCOL` is the server's: HTTP/1.1)
    pub fn new(body: Option<&str>, status_code: Option<u16>, status_description: Option<&str>, protocol_version: Option<&str>) -> Result<HTTPResponse, String> {
        let mut r = HTTPResponse::default();
        r.set_body(body);
        if let Some(code) = status_code.filter(|c| *c != 0) {
            r.set_status_code(code, status_description)?;
        }
        r.set_protocol_version(protocol_version.filter(|v| !v.is_empty()).unwrap_or("1.1"));
        Ok(r)
    }

    /// `new HTTPResponse($body)`
    pub fn create(body: &str) -> HTTPResponse {
        let mut r = HTTPResponse::default();
        r.set_body(Some(body));
        r.set_protocol_version("1.1");
        r
    }

    /// setProtocolVersion($protocolVersion)
    pub fn set_protocol_version(&mut self, protocol_version: &str) -> &mut Self {
        self.protocol_version = protocol_version.to_string();
        self
    }

    /// setStatusCode($code, $description = null): InvalidArgumentException for an unknown code
    pub fn set_status_code(&mut self, code: u16, description: Option<&str>) -> Result<&mut Self, String> {
        let Some(default) = status_codes(code) else {
            return Err(format!("Unrecognised HTTP status code '{code}'"));
        };
        self.status_code = code;
        self.status_description = description.filter(|d| !d.is_empty()).unwrap_or(default).to_string();
        Ok(self)
    }

    /// setStatusDescription($description)
    pub fn set_status_description(&mut self, description: &str) -> &mut Self {
        self.status_description = description.to_string();
        self
    }

    /// getProtocolVersion()
    pub fn get_protocol_version(&self) -> &str {
        &self.protocol_version
    }

    /// getStatusCode()
    pub fn get_status_code(&self) -> u16 {
        self.status_code
    }

    /// getStatusDescription(): without line breaks
    pub fn get_status_description(&self) -> String {
        self.status_description.replace(['\r', '\n'], "")
    }

    /// isError()
    pub fn is_error(&self) -> bool {
        let code = self.get_status_code();
        code != 0 && !(200..=399).contains(&code)
    }

    /// setBody($body): a falsy body (null, '') is kept as it is
    pub fn set_body(&mut self, body: Option<&str>) -> &mut Self {
        self.body = body.map(str::to_string);
        self
    }

    /// getBody()
    pub fn get_body(&self) -> Option<&str> {
        self.body.as_deref()
    }

    /// addHeader($header, $value): vertical whitespace is removed from the value
    pub fn add_header(&mut self, header: &str, value: &str) -> &mut Self {
        let header = header.to_lowercase();
        let value = sanitise_header(value);
        match self.headers.iter_mut().find(|(k, _)| *k == header) {
            Some(h) => h.1 = value,
            None => self.headers.push((header, value)),
        }
        self
    }

    /// getHeader($header)
    pub fn get_header(&self, header: &str) -> Option<&str> {
        let header = header.to_lowercase();
        self.headers.iter().find(|(k, _)| *k == header).map(|(_, v)| v.as_str())
    }

    /// getHeaders()
    pub fn get_headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// removeHeader($header)
    pub fn remove_header(&mut self, header: &str) -> &mut Self {
        let header = header.to_lowercase();
        self.headers.retain(|(k, _)| *k != header);
        self
    }

    /// redirect($dest, $code = 302): an invalid redirect code is 302 (with a warning)
    pub fn redirect(&mut self, dest: &str, code: u16) -> &mut Self {
        let code = if REDIRECT_CODES.contains(&code) { code } else { 302 };
        let _ = self.set_status_code(code, None);
        self.add_header("location", dest);
        self
    }

    /// htmlRedirect(): the page for a redirect after the headers were sent
    pub fn html_redirect(&self, absolute_location: &str) -> String {
        let url_att = raw2htmlatt(absolute_location);
        let url_js = raw2js(absolute_location);
        format!(
            "<p>Redirecting to <a href=\"{url_att}\" title=\"Click this link if your browser does not redirect you\">{url_att}...</a></p>\n<meta http-equiv=\"refresh\" content=\"1; url={url_att}\" />\n<script>setTimeout(function(){{\n\twindow.location.href = \"{url_js}\";\n}}, 50);</script>"
        )
    }

    /// output(): the status line, headers and body for the server (the headers are not sent
    /// yet when the application returns, so a redirect is never an HTML redirect)
    pub fn output(&self) -> Response {
        let mut headers: Vec<(&'static str, String)> = self.headers.iter().map(|(k, v)| (intern(k), v.clone())).collect();
        if status_codes(self.status_code) != Some(self.get_status_description().as_str()) {
            headers.push((REASON_PHRASE_HEADER, self.get_status_description()));
        }
        Response { status: self.status_code, headers, body: self.body.clone().unwrap_or_default() }
    }

    /// isFinished()
    pub fn is_finished(&self) -> bool {
        self.is_redirect() || self.is_error()
    }

    /// isRedirect()
    pub fn is_redirect(&self) -> bool {
        REDIRECT_CODES.contains(&self.get_status_code())
    }

    /// The response the server produced (status line description from the reason phrase
    /// header), as the application would have built it
    pub fn from_response(response: &Response) -> HTTPResponse {
        let mut r = HTTPResponse { headers: vec![], ..HTTPResponse::default() };
        r.set_protocol_version("1.1");
        r.status_code = response.status;
        r.status_description = status_codes(response.status).unwrap_or("").to_string();
        for (k, v) in &response.headers {
            if *k == REASON_PHRASE_HEADER {
                r.status_description = v.clone();
            } else {
                r.add_header(k, v);
            }
        }
        r.body = Some(response.body.clone());
        r
    }
}

/// `(string)$response`
impl std::fmt::Display for HTTPResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<String> = self.headers.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        write!(
            f,
            "HTTP/{} {} {}\r\n{}\r\n\r\n{}",
            self.get_protocol_version(),
            self.get_status_code(),
            self.get_status_description(),
            headers.join("\r\n"),
            self.get_body().unwrap_or("")
        )
    }
}

/// sanitiseHeader(): `preg_replace('/\v/', '', $value)`
fn sanitise_header(value: &str) -> String {
    value.chars().filter(|c| !matches!(c, '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')).collect()
}

/// The server's header names are static: header names of the application are interned once
fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap();
    if let Some(n) = names.get(name) {
        return n;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_headers_and_string() {
        let mut r = HTTPResponse::new(Some("hi"), Some(404), None, Some("1.1")).unwrap();
        assert_eq!(r.get_status_description(), "Not Found");
        assert!(r.is_error() && r.is_finished());
        assert!(r.set_status_code(299, None).is_err());
        r.add_header("X-Test", "a\r\nb");
        assert_eq!(r.get_header("x-test"), Some("ab"));
        r.redirect("/x", 999);
        assert_eq!(r.get_status_code(), 302);
        assert_eq!(
            r.to_string(),
            "HTTP/1.1 302 Found\r\ncontent-type: text/html; charset=utf-8\r\nx-test: ab\r\nlocation: /x\r\n\r\nhi"
        );
    }
}
