//! `SilverStripe\Control\HTTPResponse_Exception` – an exception that carries the response to send
//! (httpError() and friends).

use super::http_response::HTTPResponse;

#[derive(Clone, Debug, PartialEq)]
/// `SilverStripe\Control\HTTPResponse_Exception`: carries the response to send.
pub struct HTTPResponseException {
    response: HTTPResponse,
}

/// $body of the constructor: a response, or a string body
pub enum ExceptionBody<'a> {
    /// A complete response.
    Response(HTTPResponse),
    /// A string body (None for no body).
    Body(Option<&'a str>),
}

impl HTTPResponseException {
    /// __construct($body = null, $statusCode = null, $statusDescription = null)
    pub fn new(body: ExceptionBody, status_code: Option<u16>, status_description: Option<&str>) -> Result<HTTPResponseException, String> {
        let response = match body {
            ExceptionBody::Response(mut r) => {
                if let Some(code) = status_code.filter(|c| *c != 0) {
                    r.set_status_code(code, None)?;
                }
                if let Some(d) = status_description.filter(|d| !d.is_empty()) {
                    r.set_status_description(d);
                }
                r
            }
            ExceptionBody::Body(body) => {
                let mut r = HTTPResponse::new(body, status_code, status_description, None)?;
                r.add_header("Content-Type", "text/plain");
                r
            }
        };
        Ok(HTTPResponseException { response })
    }

    /// getMessage(): the body of the response
    pub fn get_message(&self) -> String {
        self.response.get_body().unwrap_or("").to_string()
    }

    /// getCode(): the status code of the response
    pub fn get_code(&self) -> u16 {
        self.response.get_status_code()
    }

    /// getResponse()
    pub fn get_response(&self) -> &HTTPResponse {
        &self.response
    }

    /// The response, taken
    pub fn into_response(self) -> HTTPResponse {
        self.response
    }

    /// setResponse(HTTPResponse $response)
    pub fn set_response(&mut self, response: HTTPResponse) {
        self.response = response;
    }
}

impl std::fmt::Display for HTTPResponseException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.get_message())
    }
}

impl std::error::Error for HTTPResponseException {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_and_response() {
        let e = HTTPResponseException::new(ExceptionBody::Body(Some("nope")), Some(404), None).unwrap();
        assert_eq!((e.get_code(), e.get_message().as_str()), (404, "nope"));
        assert_eq!(e.get_response().get_header("content-type"), Some("text/plain"));
        let e = HTTPResponseException::new(ExceptionBody::Response(HTTPResponse::create("x")), Some(403), Some("Denied")).unwrap();
        assert_eq!((e.get_code(), e.get_response().get_status_description().as_str()), (403, "Denied"));
        assert_eq!(e.get_response().get_header("content-type"), Some("text/html; charset=utf-8"));
    }
}
