//! `SilverStripe\Control\HTTPRequest` – the request as the application routes it: method, URL
//! split into parts (shifted as handlers match them), GET/POST vars, headers, the URL parameters
//! of the matched rules and the session. HTTPRequestBuilder makes one from the server's request.

use std::cell::RefCell;
use std::net::IpAddr;
use std::rc::Rc;

use super::http_mime_types::mime_type_for_extension;
use super::http_response::HTTPResponse;
use super::session::Session;
use crate::core::array_lib::ArrayLib;
use crate::core::class_info::ClassInfo;
use crate::php_serialize::PhpValue;

/// The URL parameters (`$Action`, `$ID`, …): name => value or null, in order
pub type Params = Vec<(String, Option<String>)>;

const CONTROLLER: &str = "SilverStripe\\Control\\Controller";

#[derive(Clone)]
/// `SilverStripe\Control\HTTPRequest`: the request as the application routes it.
pub struct HTTPRequest {
    url: String,
    dir_parts: Vec<String>,
    extension: Option<String>,
    http_method: String,
    scheme: String,
    ip: Option<String>,
    get_vars: PhpValue,
    post_vars: PhpValue,
    /// lower-cased name => value, in order
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    all_params: Params,
    latest_params: Params,
    route_params: Params,
    unshifted_but_parsed_parts: usize,
    session: Option<Rc<RefCell<Session>>>,
}

impl std::fmt::Debug for HTTPRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HTTPRequest").field("http_method", &self.http_method).field("url", &self.url).field("dir_parts", &self.dir_parts).finish()
    }
}

/// `$params[$name]` (isset)
pub fn param_of<'a>(params: &'a Params, name: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.as_deref())
}

fn set_param(params: &mut Params, name: &str, value: Option<String>) {
    match params.iter_mut().find(|(k, _)| k == name) {
        Some(p) => p.1 = value,
        None => params.push((name.to_string(), value)),
    }
}

/// PHP truthiness of a parameter value
fn truthy(v: &Option<String>) -> bool {
    v.as_deref().is_some_and(|s| !s.is_empty() && s != "0")
}

/// is_subclass_of($class, $parent) over the class manifest
fn is_subclass_of(class: &str, parent: &str) -> bool {
    let ancestry = ClassInfo::ancestry(class);
    ancestry.len() > 1 && ancestry[..ancestry.len() - 1].iter().any(|(lower, _)| *lower == parent.to_lowercase())
}

fn array_or_empty(v: PhpValue) -> PhpValue {
    match v {
        PhpValue::Array(_) => v,
        PhpValue::Null => PhpValue::Array(vec![]),
        v => PhpValue::Array(vec![(crate::php_serialize::Key::Int(0), v)]),
    }
}

impl HTTPRequest {
    /// __construct($httpMethod, $url, $getVars = [], $postVars = [], $body = null)
    pub fn new(http_method: &str, url: &str, get_vars: PhpValue, post_vars: PhpValue, body: Option<Vec<u8>>) -> HTTPRequest {
        let mut r = HTTPRequest {
            http_method: http_method.to_uppercase(),
            get_vars: array_or_empty(get_vars),
            post_vars: array_or_empty(post_vars),
            body,
            scheme: "http".into(),
            url: String::new(),
            dir_parts: vec![],
            extension: None,
            ip: None,
            headers: vec![],
            all_params: vec![],
            latest_params: vec![],
            route_params: vec![],
            unshifted_but_parsed_parts: 0,
            session: None,
        };
        r.set_url(url);
        r
    }

    /// setUrl($url): a relative URL (or one with leading slashes) loses its extra slashes; a
    /// trailing `.ext` is the extension
    pub fn set_url(&mut self, url: &str) -> &mut Self {
        self.url = url.to_string();
        self.extension = None;
        if super::director::is_relative_url(url) || url.starts_with('/') {
            let mut collapsed = String::new();
            for c in self.url.chars() {
                if c == '/' && collapsed.ends_with('/') {
                    continue;
                }
                collapsed.push(c);
            }
            let collapsed = collapsed.strip_prefix('/').unwrap_or(&collapsed).to_string();
            self.url = collapsed.strip_suffix('/').unwrap_or(&collapsed).to_string();
        }
        // /^(.+)\.([A-Za-z][A-Za-z0-9]*)$/
        if let Some(dot) = self.url.rfind('.') {
            let ext = &self.url[dot + 1..];
            let valid = ext.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && ext.chars().all(|c| c.is_ascii_alphanumeric());
            if dot > 0 && valid && !self.url[..dot].contains('\n') {
                self.extension = Some(ext.to_string());
                self.url.truncate(dot);
            }
        }
        self.dir_parts = if self.url.is_empty() { vec![] } else { split_slashes(&self.url) };
        self
    }

    /// isGET()
    pub fn is_get(&self) -> bool {
        self.http_method == "GET"
    }

    /// isPOST()
    pub fn is_post(&self) -> bool {
        self.http_method == "POST"
    }

    /// isPUT()
    pub fn is_put(&self) -> bool {
        self.http_method == "PUT"
    }

    /// isDELETE()
    pub fn is_delete(&self) -> bool {
        self.http_method == "DELETE"
    }

    /// isHEAD()
    pub fn is_head(&self) -> bool {
        self.http_method == "HEAD"
    }

    /// setBody($body)
    pub fn set_body(&mut self, body: Option<Vec<u8>>) -> &mut Self {
        self.body = body;
        self
    }

    /// getBody()
    pub fn get_body(&self) -> Option<&[u8]> {
        self.body.as_deref()
    }

    /// getVars()
    pub fn get_vars(&self) -> &PhpValue {
        &self.get_vars
    }

    /// postVars()
    pub fn post_vars(&self) -> &PhpValue {
        &self.post_vars
    }

    /// requestVars(): ArrayLib::array_merge_recursive($getVars, $postVars)
    pub fn request_vars(&self) -> PhpValue {
        ArrayLib::array_merge_recursive(&[&self.get_vars, &self.post_vars])
    }

    /// getVar($name)
    pub fn get_var(&self, name: &str) -> Option<&PhpValue> {
        self.get_vars.get(name).filter(|v| !matches!(v, PhpValue::Null))
    }

    /// postVar($name)
    pub fn post_var(&self, name: &str) -> Option<&PhpValue> {
        self.post_vars.get(name).filter(|v| !matches!(v, PhpValue::Null))
    }

    /// requestVar($name): POST wins over GET
    pub fn request_var(&self, name: &str) -> Option<&PhpValue> {
        self.post_var(name).or_else(|| self.get_var(name))
    }

    /// getExtension()
    pub fn get_extension(&self) -> Option<&str> {
        self.extension.as_deref()
    }

    /// isMedia()
    pub fn is_media(&self) -> bool {
        self.get_extension().is_some_and(|e| ["css", "js", "jpg", "jpeg", "gif", "png", "bmp", "ico"].contains(&e))
    }

    /// addHeader($header, $value)
    pub fn add_header(&mut self, header: &str, value: &str) -> &mut Self {
        let header = header.to_lowercase();
        match self.headers.iter_mut().find(|(k, _)| *k == header) {
            Some(h) => h.1 = value.to_string(),
            None => self.headers.push((header, value.to_string())),
        }
        self
    }

    /// getHeaders()
    pub fn get_headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// getHeader($header)
    pub fn get_header(&self, header: &str) -> Option<&str> {
        let header = header.to_lowercase();
        self.headers.iter().find(|(k, _)| *k == header).map(|(_, v)| v.as_str())
    }

    /// removeHeader($header)
    pub fn remove_header(&mut self, header: &str) -> &mut Self {
        let header = header.to_lowercase();
        self.headers.retain(|(k, _)| *k != header);
        self
    }

    /// getURL($includeGetVars = false)
    pub fn get_url(&self, include_get_vars: bool) -> String {
        let mut url = match self.get_extension().filter(|e| !e.is_empty()) {
            Some(ext) => format!("{}.{ext}", self.url),
            None => self.url.clone(),
        };
        if include_get_vars {
            if matches!(&self.get_vars, PhpValue::Array(a) if !a.is_empty()) {
                url.push('?');
                url.push_str(&super::http_build_query(&self.get_vars));
            }
        } else if let Some(p) = url.find('?') {
            url.truncate(p);
        }
        url
    }

    /// isAjax()
    pub fn is_ajax(&self) -> bool {
        self.request_var("ajax").is_some_and(|v| !v.is_empty()) || self.get_header("x-requested-with") == Some("XMLHttpRequest")
    }

    /// offsetExists($offset)
    pub fn offset_exists(&self, offset: &str) -> bool {
        self.request_var(offset).is_some()
    }

    /// offsetGet($offset)
    pub fn offset_get(&self, offset: &str) -> Option<&PhpValue> {
        self.request_var(offset)
    }

    /// offsetSet($offset, $value): a GET variable
    pub fn offset_set(&mut self, offset: &str, value: PhpValue) {
        self.get_vars.set(offset, value);
    }

    /// offsetUnset($offset)
    pub fn offset_unset(&mut self, offset: &str) {
        self.get_vars.remove(offset);
        self.post_vars.remove(offset);
    }

    /// send_file($fileData, $fileName, $mimeType = null)
    pub fn send_file(file_data: &str, file_name: &str, mime_type: Option<&str>) -> HTTPResponse {
        let mime_type = match mime_type.filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => {
                let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
                mime_type_for_extension(&ext).unwrap_or("application/unknown").to_string()
            }
        };
        let name = addslashes(file_name);
        let mut response = HTTPResponse::create(file_data);
        response.add_header("content-type", &format!("{mime_type}; name=\"{name}\""));
        response.add_header("content-disposition", &format!("attachment; filename=\"{name}\""));
        response.add_header("content-length", &file_data.len().to_string());
        response
    }

    /// match($pattern, $shiftOnSuccess = false): the URL parameters of the pattern (or
    /// `_matched` / `Matched` when it has none), None when the URL does not match
    pub fn match_pattern(&mut self, pattern: &str, shift_on_success: bool) -> Option<Params> {
        let mut pattern = pattern.to_string();
        // Check if a specific method is required
        if let Some((method, rest)) = split_method(&pattern) {
            if method != self.http_method {
                return None;
            }
            pattern = rest;
        }
        // Special case for the root URL controller (designated as an empty string, or a slash)
        if pattern.is_empty() || pattern == "/" {
            return self.dir_parts.is_empty().then(|| vec![("Matched".to_string(), Some("1".to_string()))]);
        }
        // Check for the '//' marker that represents the "shifting point"
        let mut shift_count;
        let mut pattern_parts: Vec<String>;
        if let Some(point) = pattern.find("//") {
            shift_count = pattern[..point].matches('/').count() + 1;
            pattern = pattern.replace("//", "/");
            pattern_parts = pattern.split('/').map(str::to_string).collect();
        } else {
            pattern_parts = pattern.split('/').map(str::to_string).collect();
            shift_count = pattern_parts.len();
        }
        // Filter out any "empty" matching parts - either from an initial / or a trailing /
        pattern_parts.retain(|p| !p.is_empty() && p != "0");

        let mut arguments: Params = vec![];
        let mut i = 0;
        while i < pattern_parts.len() {
            let part = pattern_parts[i].trim().to_string();
            if part.starts_with('$') {
                // A variable ending in ! is required
                let (var_required, var_name) = match part.strip_suffix('!') {
                    Some(p) => (true, p[1..].to_string()),
                    None => (false, part[1..].to_string()),
                };
                // Fail if a required variable isn't populated
                if var_required && self.dir_parts.get(i).is_none() {
                    return None;
                }
                if var_name == "*" || var_name == "@" {
                    pattern_parts.pop();
                    shift_count = pattern_parts.len();
                    if var_name == "*" {
                        pattern_parts.extend(self.dir_parts.iter().skip(i).cloned());
                    } else {
                        let remaining = self.dir_parts.len().saturating_sub(i);
                        for j in 1..=remaining {
                            arguments.push((format!("${j}"), self.dir_parts.get(j + i - 1).cloned()));
                        }
                        pattern_parts.extend(arguments.iter().map(|(k, _)| k.clone()));
                    }
                    break;
                }
                set_param(&mut arguments, &var_name, self.dir_parts.get(i).cloned());
                if part == "$Controller" {
                    let controller = param_of(&arguments, "Controller").unwrap_or("");
                    if !ClassInfo::exists(controller) || !is_subclass_of(controller, CONTROLLER) {
                        return None;
                    }
                }
            } else if self.dir_parts.get(i).is_some_and(|d| format!("{d}.{}", self.extension.as_deref().unwrap_or("")) == part) {
                // Literal parts with extension
            } else if self.dir_parts.get(i) != Some(&part) {
                // Literal parts must always be there
                return None;
            }
            i += 1;
        }

        if shift_on_success {
            self.shift(shift_count);
            // We keep track of pattern parts that we looked at but didn't shift off.
            self.unshifted_but_parsed_parts = pattern_parts.len().saturating_sub(shift_count);
        }
        self.latest_params = arguments.clone();
        // Load the arguments that actually have a value into allParams
        for (k, v) in &arguments {
            if truthy(v) || param_of(&self.all_params, k).is_none() {
                set_param(&mut self.all_params, k, v.clone());
            }
        }
        if arguments.is_empty() {
            arguments.push(("_matched".to_string(), Some("1".to_string())));
        }
        Some(arguments)
    }

    /// allParams()
    pub fn all_params(&self) -> &Params {
        &self.all_params
    }

    /// shiftAllParams(): the first parameter; the others move up one place, the next unparsed URL
    /// part comes in last
    pub fn shift_all_params(&mut self) -> Option<String> {
        let keys: Vec<String> = self.all_params.iter().map(|(k, _)| k.clone()).collect();
        let mut values: Vec<Option<String>> = self.all_params.iter().map(|(_, v)| v.clone()).collect();
        let value = if values.is_empty() { None } else { values.remove(0) };
        // push additional unparsed URL parts onto the parameter stack
        if let Some(part) = self.dir_parts.get(self.unshifted_but_parsed_parts) {
            values.push(Some(part.clone()));
        }
        for (position, key) in keys.iter().enumerate() {
            set_param(&mut self.all_params, key, values.get(position).cloned().flatten());
        }
        value
    }

    /// latestParams()
    pub fn latest_params(&self) -> &Params {
        &self.latest_params
    }

    /// latestParam($name)
    pub fn latest_param(&self, name: &str) -> Option<&str> {
        param_of(&self.latest_params, name)
    }

    /// routeParams()
    pub fn route_params(&self) -> &Params {
        &self.route_params
    }

    /// setRouteParams($params)
    pub fn set_route_params(&mut self, params: Params) -> &mut Self {
        self.route_params = params;
        self
    }

    /// params(): array_merge($allParams, $routeParams)
    pub fn params(&self) -> Params {
        let mut out = self.all_params.clone();
        for (k, v) in &self.route_params {
            set_param(&mut out, k, v.clone());
        }
        out
    }

    /// param($name)
    pub fn param(&self, name: &str) -> Option<String> {
        param_of(&self.params(), name).map(str::to_string)
    }

    /// remaining(): the URL parts not shifted yet
    pub fn remaining(&self) -> String {
        self.dir_parts.join("/")
    }

    /// isEmptyPattern($pattern)
    pub fn is_empty_pattern(&self, pattern: &str) -> bool {
        let pattern = split_method(pattern).map(|(_, p)| p).unwrap_or_else(|| pattern.to_string());
        pattern.trim().is_empty()
    }

    /// shift($count = 1): the shifted parts (one part for a count of 1)
    pub fn shift(&mut self, count: usize) -> Vec<String> {
        let n = count.min(self.dir_parts.len());
        self.dir_parts.drain(..n).collect()
    }

    /// shift(): one part
    pub fn shift_one(&mut self) -> Option<String> {
        (!self.dir_parts.is_empty()).then(|| self.dir_parts.remove(0))
    }

    /// allParsed()
    pub fn all_parsed(&self) -> bool {
        self.dir_parts.len() <= self.unshifted_but_parsed_parts
    }

    /// getHost()
    pub fn get_host(&self) -> Option<&str> {
        self.get_header("host")
    }

    /// getIP()
    pub fn get_ip(&self) -> Option<&str> {
        self.ip.as_deref()
    }

    /// setIP($ip): InvalidArgumentException for an invalid IP
    pub fn set_ip(&mut self, ip: &str) -> Result<&mut Self, String> {
        if ip.parse::<IpAddr>().is_err() {
            return Err(format!("Invalid ip {ip}"));
        }
        self.ip = Some(ip.to_string());
        Ok(self)
    }

    /// getAcceptMimetypes($includeQuality = false)
    pub fn get_accept_mimetypes(&self, include_quality: bool) -> Vec<String> {
        let accept = self.get_header("accept").unwrap_or("");
        accept
            .split(',')
            .map(|m| m.trim_matches(|c: char| c.is_ascii_whitespace()))
            .map(|m| if include_quality { m.to_string() } else { m.split(';').next().unwrap_or("").to_string() })
            .collect()
    }

    /// httpMethod()
    pub fn http_method(&self) -> &str {
        &self.http_method
    }

    /// setHttpMethod($method): InvalidArgumentException for an unknown method
    pub fn set_http_method(&mut self, method: &str) -> Result<&mut Self, String> {
        if !Self::is_valid_http_method(method) {
            return Err("HTTPRequest::setHttpMethod: Invalid HTTP method".into());
        }
        self.http_method = method.to_uppercase();
        Ok(self)
    }

    /// getScheme()
    pub fn get_scheme(&self) -> &str {
        &self.scheme
    }

    /// setScheme($scheme)
    pub fn set_scheme(&mut self, scheme: &str) -> &mut Self {
        self.scheme = scheme.to_string();
        self
    }

    /// isValidHttpMethod($method)
    fn is_valid_http_method(method: &str) -> bool {
        ["GET", "POST", "PUT", "DELETE", "HEAD"].contains(&method.to_uppercase().as_str())
    }

    /// hasSession()
    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// getSession(): BadMethodCallException without one
    pub fn get_session(&self) -> Result<Rc<RefCell<Session>>, String> {
        self.session.clone().ok_or_else(|| "No session available for this HTTPRequest".to_string())
    }

    /// setSession($session)
    pub fn set_session(&mut self, session: Rc<RefCell<Session>>) -> &mut Self {
        self.session = Some(session);
        self
    }
}

/// `/^([A-Za-z]+) +(.*)$/`: the HTTP method and the rest of a rule pattern
fn split_method(pattern: &str) -> Option<(String, String)> {
    let letters = pattern.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    if letters == 0 || !pattern[letters..].starts_with(' ') || pattern.contains('\n') {
        return None;
    }
    let rest = pattern[letters..].trim_start_matches(' ');
    Some((pattern[..letters].to_string(), rest.to_string()))
}

/// preg_split('|/+|', $url)
fn split_slashes(url: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut prev_slash = false;
    for c in url.chars() {
        if c == '/' {
            if !prev_slash {
                out.push(String::new());
            }
            prev_slash = true;
        } else {
            out.last_mut().unwrap().push(c);
            prev_slash = false;
        }
    }
    out
}

/// addslashes()
fn addslashes(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\'' | '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(url: &str) -> HTTPRequest {
        HTTPRequest::new("GET", url, PhpValue::Array(vec![]), PhpValue::Array(vec![]), None)
    }

    #[test]
    fn url_and_extension() {
        let r = req("//admin//pages/edit.json/");
        assert_eq!(r.get_url(false), "admin/pages/edit.json");
        assert_eq!(r.get_extension(), Some("json"));
        assert_eq!(r.remaining(), "admin/pages/edit");
    }

    #[test]
    fn match_and_shift() {
        let mut r = req("admin/pages/edit/show/5");
        assert!(r.match_pattern("POST admin", false).is_none());
        let m = r.match_pattern("admin//$Action/$ID/$OtherID", true).unwrap();
        assert_eq!(param_of(&m, "Action"), Some("pages"));
        assert_eq!(param_of(&m, "OtherID"), Some("show"));
        assert_eq!(r.remaining(), "pages/edit/show/5");
        assert!(!r.all_parsed());
        let m = r.match_pattern("$Action//$ID/$OtherID", true).unwrap();
        assert_eq!(param_of(&m, "Action"), Some("pages"));
        assert_eq!(r.remaining(), "edit/show/5");
        assert_eq!(r.shift_all_params(), Some("pages".to_string()));
        assert_eq!(r.param("Action"), Some("edit".to_string()));
        let m = r.match_pattern("$Action/$@", true).unwrap();
        assert_eq!(param_of(&m, "$1"), Some("show"));
        assert_eq!(param_of(&m, "$2"), Some("5"));
        assert!(r.match_pattern("", false).is_none());
        assert!(req("").match_pattern("", false).is_some());
    }
}
