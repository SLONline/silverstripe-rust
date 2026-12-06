//! HTTPRequest – the parts of the incoming request the application needs.

use super::{parse_query, urldecode};
use crate::php_ops::parse_str_pairs;
use crate::php_serialize::PhpValue;

/// A part of a multipart/form-data body
#[derive(Clone, Debug)]
pub struct MultipartPart {
    /// The form field name.
    pub name: String,
    /// the file name of a file part (`filename=""` for a file input without a file)
    pub filename: Option<String>,
    /// The part's Content-Type, if given.
    pub content_type: Option<String>,
    /// The part's raw content.
    pub data: Vec<u8>,
}

/// An uploaded file (`$_FILES[$name]`: name, type, size, error; tmp_name is the data here)
#[derive(Clone, Debug)]
pub struct UploadedFile {
    /// The client's file name (base name only).
    pub name: String,
    /// The part's Content-Type (empty if not given).
    pub content_type: String,
    /// The size in bytes.
    pub size: usize,
    /// UPLOAD_ERR_* (0: UPLOAD_ERR_OK, 4: UPLOAD_ERR_NO_FILE)
    pub error: i64,
    /// The file content (PHP's tmp_name file).
    pub data: Vec<u8>,
}

impl UploadedFile {
    /// the `$_FILES` entry of a file part
    pub fn from_part(part: MultipartPart) -> UploadedFile {
        let filename = part.filename.unwrap_or_default();
        // UPLOAD_ERR_NO_FILE: a file input sent without a file
        let error = if filename.is_empty() { 4 } else { 0 };
        // PHP keeps the base name of the client's file name
        let filename = filename.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        UploadedFile { name: filename, content_type: part.content_type.unwrap_or_default(), size: part.data.len(), data: part.data, error }
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

#[derive(Clone, Debug, Default)]
/// The raw request as the server received it (stands in for `$_SERVER`, `$_GET`, `$_POST`, `$_COOKIE`, `php://input`).
pub struct HttpRequest {
    /// The HTTP method as sent.
    pub method: String,
    /// path with leading slash, not decoded
    pub path: String,
    /// The raw query string (without `?`), if any.
    pub query: Option<String>,
    /// The Host header value.
    pub host: String,
    /// The request headers (name, value), in order.
    pub headers: Vec<(String, String)>,
    /// The raw body.
    pub body: Vec<u8>,
    /// HTTPRequest::getIP()
    pub ip: String,
    /// HTTPRequest::getScheme(); empty means `http` (TrustedProxyMiddleware sets the forwarded one)
    pub scheme: String,
}

impl HttpRequest {
    /// HTTPRequest::getScheme()
    pub fn scheme(&self) -> &str {
        if self.scheme.is_empty() { "http" } else { &self.scheme }
    }

    /// The value of the first header named `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// `$_COOKIE[$name]` (PHP decodes cookie values with urldecode)
    pub fn cookie(&self, name: &str) -> Option<String> {
        let mut found = None;
        for h in self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")) {
            for part in h.1.split(';') {
                let part = part.trim_start_matches([' ', '\t']);
                let (k, v) = part.split_once('=').unwrap_or((part, ""));
                // first occurrence wins in PHP
                if k == name && found.is_none() {
                    found = Some(urldecode(v));
                }
            }
        }
        found
    }

    /// Whether the method is POST (case-insensitive).
    pub fn is_post(&self) -> bool {
        self.method.eq_ignore_ascii_case("POST")
    }

    /// `$_GET`
    pub fn get_vars(&self) -> Vec<(String, String)> {
        parse_query(self.query.as_deref().unwrap_or(""))
    }

    /// `$_POST` (application/x-www-form-urlencoded, or the text parts of multipart/form-data)
    pub fn post_vars(&self) -> Vec<(String, String)> {
        if !self.is_post() {
            return vec![];
        }
        if self.multipart_boundary().is_some() {
            return self
                .multipart_parts()
                .into_iter()
                .filter(|p| p.filename.is_none())
                .map(|p| (p.name, String::from_utf8_lossy(&p.data).into_owned()))
                .collect();
        }
        parse_query(&String::from_utf8_lossy(&self.body))
    }

    /// The boundary of a multipart/form-data body
    fn multipart_boundary(&self) -> Option<String> {
        let ct = self.header("content-type")?;
        let (mime, params) = ct.split_once(';')?;
        if !mime.trim().eq_ignore_ascii_case("multipart/form-data") {
            return None;
        }
        params.split(';').find_map(|p| {
            let (k, v) = p.trim().split_once('=')?;
            k.trim().eq_ignore_ascii_case("boundary").then(|| v.trim().trim_matches('"').to_string())
        })
    }

    /// The parts of a multipart/form-data body (PHP's rfc1867 handler: `$_POST` and `$_FILES`)
    pub fn multipart_parts(&self) -> Vec<MultipartPart> {
        let Some(boundary) = self.multipart_boundary() else { return vec![] };
        let delim = format!("--{boundary}").into_bytes();
        let body = &self.body;
        let mut parts = vec![];
        let mut pos = match find(body, &delim, 0) {
            Some(p) => p + delim.len(),
            None => return parts,
        };
        loop {
            // "--" after the delimiter ends the body
            if body[pos..].starts_with(b"--") {
                break;
            }
            // skip the CRLF after the delimiter
            if body[pos..].starts_with(b"\r\n") {
                pos += 2;
            }
            let Some(head_end) = find(body, b"\r\n\r\n", pos) else { break };
            let head = String::from_utf8_lossy(&body[pos..head_end]).into_owned();
            let data_start = head_end + 4;
            let mut next_delim = delim.clone();
            next_delim.splice(0..0, b"\r\n".iter().copied());
            let Some(data_end) = find(body, &next_delim, data_start) else { break };
            let mut part = MultipartPart { name: String::new(), filename: None, content_type: None, data: body[data_start..data_end].to_vec() };
            for line in head.split("\r\n") {
                let Some((k, v)) = line.split_once(':') else { continue };
                if k.trim().eq_ignore_ascii_case("content-disposition") {
                    for param in v.split(';').skip(1) {
                        let Some((pk, pv)) = param.trim().split_once('=') else { continue };
                        let pv = pv.trim().trim_matches('"').to_string();
                        match pk.trim().to_ascii_lowercase().as_str() {
                            "name" => part.name = pv,
                            "filename" => part.filename = Some(pv),
                            _ => {}
                        }
                    }
                } else if k.trim().eq_ignore_ascii_case("content-type") {
                    part.content_type = Some(v.trim().to_string());
                }
            }
            if !part.name.is_empty() {
                parts.push(part);
            }
            pos = data_end + next_delim.len();
        }
        parts
    }

    /// `$_FILES[$name]` (HTTPRequest::postVar() of a file field): the uploaded file of a multipart body
    pub fn uploaded_file(&self, name: &str) -> Option<UploadedFile> {
        if !self.is_post() {
            return None;
        }
        let part = self.multipart_parts().into_iter().find(|p| p.name == name && p.filename.is_some())?;
        Some(UploadedFile::from_part(part))
    }

    /// The file parts of a multipart body with their field names (`Image[Uploads][]`), as uploaded files
    pub fn uploaded_files(&self) -> Vec<(String, UploadedFile)> {
        if !self.is_post() {
            return vec![];
        }
        self.multipart_parts().into_iter().filter(|p| p.filename.is_some()).map(|p| (p.name.clone(), UploadedFile::from_part(p))).collect()
    }

    /// `$_GET[$name]` (flat, last value wins).
    pub fn get_var(&self, name: &str) -> Option<String> {
        self.get_vars().into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// `$_POST[$name]` (flat, last value wins).
    pub fn post_var(&self, name: &str) -> Option<String> {
        self.post_vars().into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// HTTPRequest::requestVar() – POST wins over GET
    pub fn request_var(&self, name: &str) -> Option<String> {
        self.post_var(name).or_else(|| self.get_var(name))
    }

    /// HTTPRequest::getVars() as the PHP array (nested `a[b]` names)
    pub fn get_vars_array(&self) -> PhpValue {
        parse_str_pairs(&super::parse_query_pairs(self.query.as_deref().unwrap_or("")))
    }

    /// HTTPRequest::postVars() as the PHP array
    pub fn post_vars_array(&self) -> PhpValue {
        if !self.is_post() {
            return PhpValue::arr();
        }
        parse_str_pairs(&super::parse_query_pairs(&String::from_utf8_lossy(&self.body)))
    }

    /// HTTPRequest::requestVars(): array_merge($getVars, $postVars)
    pub fn request_vars_array(&self) -> PhpValue {
        self.get_vars_array().merge(&self.post_vars_array())
    }

    /// HTTPRequest::httpMethod()
    pub fn http_method(&self) -> String {
        self.method.to_uppercase()
    }

    /// HTTPRequest::isAjax()
    pub fn is_ajax(&self) -> bool {
        self.request_var("ajax").is_some_and(|v| !v.is_empty() && v != "0")
            || self.header("x-requested-with").is_some_and(|v| v == "XMLHttpRequest")
    }

    /// The User-Agent header (empty if missing).
    pub fn user_agent(&self) -> String {
        self.header("user-agent").unwrap_or("").to_string()
    }
}

/// `setcookie()` header value as PHP formats it (path /, HttpOnly, SameSite Strict)
pub fn set_cookie(name: &str, value: &str, expires: Option<i64>, secure: bool) -> String {
    crate::php_ops::setcookie(name, Some(value), expires.unwrap_or(0), "/", "", secure, true, "Strict").unwrap_or_default()
}

#[cfg(test)]
mod multipart_tests {
    use super::*;

    #[test]
    fn parses_fields_and_files() {
        let body = b"--XyZ\r\nContent-Disposition: form-data; name=\"SecurityID\"\r\n\r\nabc\r\n--XyZ\r\nContent-Disposition: form-data; name=\"Upload\"; filename=\"C:\\dir\\a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\nworld\r\n--XyZ--\r\n".to_vec();
        let r = HttpRequest { method: "POST".into(), headers: vec![("Content-Type".into(), "multipart/form-data; boundary=XyZ".into())], body, ..Default::default() };
        assert_eq!(r.post_vars(), vec![("SecurityID".to_string(), "abc".to_string())]);
        let f = r.uploaded_file("Upload").unwrap();
        assert_eq!(f.name, "a.txt");
        assert_eq!(f.content_type, "text/plain");
        assert_eq!(f.data, b"hello\r\nworld");
        assert_eq!(f.error, 0);
    }
}
