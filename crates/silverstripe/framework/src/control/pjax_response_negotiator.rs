//! PjaxResponseNegotiator (framework/src/Control/PjaxResponseNegotiator.php) – answers a PJAX
//! request with the JSON map of the fragments named in its `X-Pjax` header, other requests with
//! the default callback.

use crate::json::Json;

/// What PjaxResponseNegotiator::respond() produced
pub enum Negotiated {
    /// the `default` callback (no X-Pjax header, not ajax)
    Default,
    /// `json_encode($responseParts)` with `Content-Type: application/json`
    Json(String),
    /// HTTPResponse_Exception (status, message)
    Error(u16, String),
}

/// PjaxResponseNegotiator::respond(). `callback` runs the fragment callback of that name:
/// `None` when there is none, else its result (`$res ? (string) $res : $res`).
pub fn respond(
    x_pjax: Option<&str>,
    is_ajax: bool,
    has_default: bool,
    mut callback: impl FnMut(&str) -> Option<Json>,
) -> Negotiated {
    let fragments: Vec<&str> = match x_pjax.filter(|h| !h.is_empty()) {
        Some(h) => h.split(',').collect(),
        None => {
            if is_ajax {
                return Negotiated::Error(400, "Ajax requests to this URL require an X-Pjax header.".into());
            } else if !has_default {
                return Negotiated::Error(400, "Missing default response handler for this URL".into());
            }
            return Negotiated::Default;
        }
    };
    let mut parts: Vec<(String, Json)> = vec![];
    for fragment in fragments {
        match callback(fragment) {
            Some(res) => match parts.iter_mut().find(|(k, _)| k == fragment) {
                Some(e) => e.1 = res,
                None => parts.push((fragment.to_string(), res)),
            },
            None => return Negotiated::Error(400, format!("X-Pjax = '{fragment}' not supported for this URL.")),
        }
    }
    Negotiated::Json(Json::Map(parts).encode())
}

/// RequestHandler::prepareDataForPjax()
pub fn prepare_data_for_pjax(data: &Json) -> String {
    format!("<script type=\"application/json\">{}</script>", data.encode())
}

/// A fragment callback: its result (`$res ? (string) $res : $res`)
pub type Callback<'a> = Box<dyn FnMut() -> Json + 'a>;

/// SilverStripe\Control\PjaxResponseNegotiator
pub struct PjaxResponseNegotiator<'a> {
    callbacks: Vec<(String, Callback<'a>)>,
    response: super::http_response::HTTPResponse,
    fragment_override: Option<Vec<String>>,
}

impl<'a> PjaxResponseNegotiator<'a> {
    /// __construct($callbacks = [], $response = null)
    pub fn new(callbacks: Vec<(String, Callback<'a>)>, response: Option<super::http_response::HTTPResponse>) -> Self {
        PjaxResponseNegotiator { callbacks, response: response.unwrap_or_else(|| super::http_response::HTTPResponse::create("")), fragment_override: None }
    }

    /// `getResponse()`.
    pub fn get_response(&self) -> &super::http_response::HTTPResponse {
        &self.response
    }

    /// `setResponse()`.
    pub fn set_response(&mut self, response: super::http_response::HTTPResponse) {
        self.response = response;
    }

    /// respond($request, $extraCallbacks): the default callback's body, or the JSON of the fragments
    /// named in X-Pjax; HTTPResponse_Exception (400) for an unsupported request
    pub fn respond(
        &mut self,
        request: &super::http_request::HTTPRequest,
        extra_callbacks: Vec<(String, Callback<'a>)>,
    ) -> Result<super::http_response::HTTPResponse, super::http_response_exception::HTTPResponseException> {
        use super::http_response_exception::{ExceptionBody, HTTPResponseException};
        // array_merge(): an extra callback replaces the one of the same name
        for (name, cb) in extra_callbacks {
            match self.callbacks.iter_mut().find(|(n, _)| *n == name) {
                Some(e) => e.1 = cb,
                None => self.callbacks.push((name, cb)),
            }
        }
        let error = |msg: &str| HTTPResponseException::new(ExceptionBody::Body(Some(msg)), Some(400), None).expect("400 is a known status");
        let fragments: Vec<String> = if let Some(f) = &self.fragment_override {
            f.clone()
        } else if let Some(h) = request.get_header("X-Pjax").filter(|h| !h.is_empty() && *h != "0") {
            h.split(',').map(str::to_string).collect()
        } else {
            if request.is_ajax() {
                return Err(error("Ajax requests to this URL require an X-Pjax header."));
            }
            let Some((_, default)) = self.callbacks.iter_mut().find(|(n, _)| n == "default") else {
                return Err(error("Missing default response handler for this URL"));
            };
            let body = match default() {
                Json::Str(s) => s,
                Json::Null | Json::Bool(false) => String::new(),
                other => other.encode(),
            };
            self.response.set_body(Some(&body));
            return Ok(self.response.clone());
        };
        let mut parts: Vec<(String, Json)> = vec![];
        for fragment in fragments {
            let Some((_, cb)) = self.callbacks.iter_mut().find(|(n, _)| *n == fragment) else {
                return Err(error(&format!("X-Pjax = '{fragment}' not supported for this URL.")));
            };
            let res = cb();
            match parts.iter_mut().find(|(k, _)| *k == fragment) {
                Some(e) => e.1 = res,
                None => parts.push((fragment, res)),
            }
        }
        self.response.set_body(Some(&Json::Map(parts).encode()));
        self.response.add_header("Content-Type", "application/json");
        Ok(self.response.clone())
    }

    /// setCallback($fragment, $callback)
    pub fn set_callback(&mut self, fragment: &str, callback: Callback<'a>) {
        match self.callbacks.iter_mut().find(|(n, _)| n == fragment) {
            Some(e) => e.1 = callback,
            None => self.callbacks.push((fragment.to_string(), callback)),
        }
    }

    /// setFragmentOverride($fragments)
    pub fn set_fragment_override(&mut self, fragments: Vec<String>) -> &mut Self {
        self.fragment_override = Some(fragments);
        self
    }

    /// `getFragmentOverride()`.
    pub fn get_fragment_override(&self) -> Option<&[String]> {
        self.fragment_override.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::http_request::HTTPRequest;
    use crate::php_serialize::PhpValue;

    #[test]
    fn respond() {
        let mut n = PjaxResponseNegotiator::new(vec![("default".into(), Box::new(|| Json::str("page"))), ("Content".into(), Box::new(|| Json::str("<p>")))], None);
        let mut r = HTTPRequest::new("GET", "x", PhpValue::arr(), PhpValue::arr(), None);
        assert_eq!(n.respond(&r, vec![]).unwrap().get_body(), Some("page"));
        r.add_header("X-Pjax", "Content,Breadcrumbs");
        let err = n.respond(&r, vec![]).err().unwrap();
        assert_eq!(err.get_response().get_status_code(), 400);
        let res = n.respond(&r, vec![("Breadcrumbs".into(), Box::new(|| Json::Null))]).unwrap();
        assert_eq!(res.get_body(), Some("{\"Content\":\"<p>\",\"Breadcrumbs\":null}"));
        assert_eq!(res.get_header("content-type"), Some("application/json"));
    }
}
