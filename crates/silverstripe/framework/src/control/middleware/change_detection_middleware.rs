//! `SilverStripe\Control\Middleware\ChangeDetectionMiddleware` – ETag (md5 of the body) and
//! If-None-Match / If-Modified-Since: 304 (412 for a destructive request).

use md5::{Digest, Md5};

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use crate::php_ops::strtotime;

#[derive(Default)]
/// `SilverStripe\Control\Middleware\ChangeDetectionMiddleware`.
pub struct ChangeDetectionMiddleware;

impl ChangeDetectionMiddleware {
    /// generateETag($response): the existing one, else `"md5(body)"`
    pub fn generate_etag(&self, response: &HTTPResponse) -> Option<String> {
        if let Some(etag) = response.get_header("ETag").filter(|e| !e.is_empty() && *e != "0") {
            return Some(etag.to_string());
        }
        let digest = Md5::digest(response.get_body().unwrap_or("").as_bytes());
        Some(format!("\"{}\"", digest.iter().map(|b| format!("{b:02x}")).collect::<String>()))
    }

    /// sendNotModified($request, $response)
    fn send_not_modified(&self, request: &HTTPRequest, mut response: HTTPResponse) -> HTTPResponse {
        // 304 is invalid for destructive requests
        let code = if ["POST", "DELETE", "PUT"].contains(&request.http_method()) { 412 } else { 304 };
        let _ = response.set_status_code(code, None);
        response.set_body(Some(""));
        response
    }
}

impl HTTPMiddleware for ChangeDetectionMiddleware {
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        let mut response = delegate(request);
        // Ignore etag for no-store
        if response.get_header("Cache-Control").is_some_and(|c| c.contains("no-store")) {
            return response;
        }
        // Generate, assign, and conditionally check etag
        if let Some(etag) = self.generate_etag(&response) {
            response.add_header("ETag", &etag);
            if request.get_header("If-None-Match") == Some(etag.as_str()) {
                return self.send_not_modified(request, response);
            }
        }
        // Check If-Modified-Since
        let now = crate::view::dbfield::now();
        let if_modified_since = request.get_header("If-Modified-Since").filter(|v| !v.is_empty() && *v != "0").map(|v| strtotime(v, now));
        let last_modified = response.get_header("Last-Modified").filter(|v| !v.is_empty() && *v != "0").map(|v| strtotime(v, now));
        if let (Some(since), Some(modified)) = (if_modified_since, last_modified) {
            // strtotime() false compares as 0
            let ts = |t: Option<chrono::NaiveDateTime>| t.map(|t| t.and_utc().timestamp()).unwrap_or(0);
            if ts(since) >= ts(modified) {
                return self.send_not_modified(request, response);
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::php_serialize::PhpValue;

    fn run(method: &str, headers: &[(&str, &str)], response_headers: &[(&str, &str)]) -> HTTPResponse {
        let mut req = HTTPRequest::new(method, "x", PhpValue::arr(), PhpValue::arr(), None);
        for (k, v) in headers {
            req.add_header(k, v);
        }
        let rh: Vec<(String, String)> = response_headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        ChangeDetectionMiddleware.process(&mut req, &mut |_r: &mut HTTPRequest| {
            let mut r = HTTPResponse::create("hello");
            for (k, v) in &rh {
                r.add_header(k, v);
            }
            r
        })
    }

    #[test]
    fn etag_and_not_modified() {
        let etag = "\"5d41402abc4b2a76b9719d911017c592\"";
        let r = run("GET", &[], &[]);
        assert_eq!(r.get_header("etag"), Some(etag));
        assert_eq!(r.get_status_code(), 200);
        let r = run("GET", &[("If-None-Match", etag)], &[]);
        assert_eq!((r.get_status_code(), r.get_body()), (304, Some("")));
        assert_eq!(run("POST", &[("If-None-Match", etag)], &[]).get_status_code(), 412);
        let r = run("GET", &[("If-None-Match", etag)], &[("Cache-Control", "no-store")]);
        assert_eq!((r.get_status_code(), r.get_header("etag")), (200, None));
        let lm = [("Last-Modified", "Wed, 21 Oct 2015 07:28:00 GMT")];
        assert_eq!(run("GET", &[("If-Modified-Since", "Wed, 21 Oct 2015 07:28:00 GMT")], &lm).get_status_code(), 304);
        assert_eq!(run("GET", &[("If-Modified-Since", "Tue, 20 Oct 2015 07:28:00 GMT")], &lm).get_status_code(), 200);
    }
}
