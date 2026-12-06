//! `SilverStripe\Control\RequestHandler` – routes a request to an action: `url_handlers` rules of
//! the class and its parents, `allowed_actions` checks, then the action method. A handler that
//! returns another handler passes the rest of the URL on to it.
//!
//! PHP calls actions by name and inspects methods with reflection; a Rust handler says which
//! methods it has (`method_lookup`) and calls them (`call_action`).

use ::config::value::{Key, PhpArray};
use ::config::collections::config_collection_interface::Exclude;
use ::config::ConfigValue;

use super::controller::Controller;
use super::director::Director;
use super::http_request::HTTPRequest;
use super::http_response::HTTPResponse;
use super::http_response_exception::{ExceptionBody, HTTPResponseException};
use super::null_http_request::NullHTTPRequest;
use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::core::config::config_for_class::ConfigForClass;
use crate::php_ops::numeric_str;
use crate::php_serialize::PhpValue;

/// PHP class name of `RequestHandler`.
pub const CLASS: &str = "SilverStripe\\Control\\RequestHandler";
const MODEL_DATA: &str = "SilverStripe\\Model\\ModelData";

/// What an action (or handleRequest()) returns
pub enum HandlerResult {
    /// an HTTPResponse
    Response(HTTPResponse),
    /// another RequestHandler (or HasRequestHandler::getRequestHandler()) for the rest of the URL
    Handler(Box<dyn RequestHandler>),
    /// `$this`
    This,
    /// an array (customised into the handler)
    Array(PhpValue),
    /// other data: a string or rendered content
    Value(String),
    /// `null`.
    Null,
}

impl std::fmt::Debug for HandlerResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HandlerResult::Response(r) => write!(f, "Response({})", r.get_status_code()),
            HandlerResult::Handler(h) => write!(f, "Handler({})", h.class_name()),
            HandlerResult::This => write!(f, "This"),
            HandlerResult::Array(a) => write!(f, "Array({a:?})"),
            HandlerResult::Value(v) => write!(f, "Value({v:?})"),
            HandlerResult::Null => write!(f, "Null"),
        }
    }
}

/// What an action may throw
#[derive(Debug)]
pub enum ActionError {
    /// HTTPResponse_Exception
    Http(HTTPResponseException),
    /// PermissionFailureException
    PermissionFailure(String),
}

impl From<HTTPResponseException> for ActionError {
    fn from(e: HTTPResponseException) -> ActionError {
        ActionError::Http(e)
    }
}

/// A method found by method_exists() / ReflectionClass::getMethod()
#[derive(Clone, Debug, PartialEq)]
pub struct MethodInfo {
    /// Whether the method is public.
    pub public: bool,
    /// found on an extension instance, not on the class
    pub extension: bool,
    /// ReflectionMethod::getDeclaringClass()
    pub declaring_class: String,
}

/// The properties of a RequestHandler
#[derive(Clone, Debug)]
pub struct RequestHandlerState {
    /// `$request`: the request being handled.
    pub request: HTTPRequest,
    /// `$brokenOnConstruct`: the constructor did not call `parent::__construct()` (handleRequest() then panics).
    /// Unlike PHP it defaults to false.
    pub broken_on_construct: bool,
}

impl Default for RequestHandlerState {
    /// __construct(): a NullHTTPRequest
    fn default() -> RequestHandlerState {
        RequestHandlerState { request: NullHTTPRequest::new(), broken_on_construct: false }
    }
}

/// `array_change_key_case(CASE_LOWER)` and numeric keys' values lower-cased
fn lower_actions(actions: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in actions.iter() {
        match k {
            Key::Str(s) => out.insert(Key::from_str_key(&s.to_lowercase()), v.clone()),
            Key::Int(i) => out.insert(Key::Int(*i), ConfigValue::Str(v.to_php_string().to_lowercase())),
        }
    }
    out
}

fn is_numeric(s: &str) -> bool {
    numeric_str(s).is_some()
}

/// The behaviour of `SilverStripe\Control\RequestHandler`, implemented by each handler.
pub trait RequestHandler {
    /// static::class
    fn class_name(&self) -> String;

    /// The request handler properties of this object.
    fn state(&self) -> &RequestHandlerState;

    /// Mutable access to the request handler properties.
    fn state_mut(&mut self) -> &mut RequestHandlerState;

    /// method_exists($inst, $name) and ReflectionClass::getMethod() over `[$this, ...extension
    /// instances]`, in that order: one entry per instance that has the method (any casing)
    fn method_lookup(&self, name: &str) -> Vec<MethodInfo>;

    /// method_exists($this, $name): a method of the class itself (any visibility)
    fn method_exists(&self, name: &str) -> bool {
        self.method_lookup(name).iter().any(|m| !m.extension)
    }

    /// ModelData::hasMethod(): a method of the class or of an extension
    fn has_method(&self, name: &str) -> bool {
        !self.method_lookup(name).is_empty()
    }

    /// `$this->$action($request)`
    fn call_action(&mut self, action: &str, request: &mut HTTPRequest) -> Result<HandlerResult, ActionError>;

    /// `call_user_func_array([$this, $method], $arguments)` of an `->method(args)` allowed_actions rule
    fn call_access_method(&mut self, _method: &str, _arguments: &[serde_json::Value]) -> bool {
        false
    }

    /// Permission::check($code) for the current member
    fn permission_check(&self, code: &str) -> bool;

    /// extend('beforeCallActionHandler', $request, $action): the first result, if any
    fn extend_before_call_action_handler(&mut self, _request: &mut HTTPRequest, _action: &str) -> Option<HandlerResult> {
        None
    }

    /// extend('afterCallActionHandler', $request, $action, $actionRes): the first result, if any
    fn extend_after_call_action_handler(&mut self, _request: &mut HTTPRequest, _action: &str, _result: &HandlerResult) -> Option<HandlerResult> {
        None
    }

    /// extend("onBeforeHTTPError{$errorCode}") and extend('onBeforeHTTPError')
    fn extend_on_before_http_error(&mut self, _error_code: u16, _error_message: Option<&str>) {}

    /// extend('updateLink', $link, $action)
    fn extend_update_link(&self, _link: &mut String, _action: Option<&str>) {}

    /// Security::permissionFailure(null, $message)
    fn permission_failure(&mut self, message: &str) -> HandlerResult {
        let mut r = HTTPResponse::create(message);
        let _ = r.set_status_code(403, None);
        HandlerResult::Response(r)
    }

    /// `$this->getViewer($action)->process($this)` of a controller (ClassInfo::hasMethod($response,
    /// 'getViewer')): None for a handler without a viewer
    fn get_viewer_process(&mut self, _action: Option<&str>) -> Option<String> {
        None
    }

    /// ModelData::customise($data)
    fn customise(&mut self, data: PhpValue) -> HandlerResult {
        HandlerResult::Array(data)
    }

    /// static::config()
    fn config(&self) -> ConfigForClass {
        ConfigForClass::new(&self.class_name())
    }

    /// handleRequest(HTTPRequest $request): Err for an error outside of the action handling
    /// ("I can't handle sub-URLs")
    fn handle_request(&mut self, request: &mut HTTPRequest) -> Result<HandlerResult, HTTPResponseException> {
        parent::handle_request(self, request)
    }

    /// 'on this handler' (live) or 'on class …'
    fn class_message(&self) -> String {
        if Director::is_live() { "on this handler".into() } else { format!("on class {}", self.class_name()) }
    }

    /// findAction($request): the first `url_handlers` rule (of the class, then its parents up to
    /// RequestHandler) that matches, shifted off the request
    fn find_action(&self, request: &mut HTTPRequest) -> Option<(String, String)> {
        let ancestry = ClassInfo::ancestry(&self.class_name());
        for (_, handler_class) in ancestry.iter().rev() {
            // We stop after RequestHandler; in other words, at ModelData
            if handler_class == MODEL_DATA {
                break;
            }
            let Some(ConfigValue::Array(url_handlers)) = Config::inst().get(handler_class, Some("url_handlers"), Exclude::Flags(Config::UNINHERITED)) else {
                continue;
            };
            for (rule, action) in url_handlers.iter() {
                let rule = rule.as_string();
                if request.match_pattern(&rule, true).is_some() {
                    return Some((rule, action.to_php_string()));
                }
            }
        }
        None
    }

    /// addBackURLParam($link)
    fn add_back_url_param(&self, link: &str) -> String {
        match self.get_back_url() {
            Some(back) => Controller::join_links(&[link, &format!("?BackURL={}", super::urlencode(&back))]),
            None => link.to_string(),
        }
    }

    /// handleAction($request, $action)
    fn handle_action(&mut self, request: &mut HTTPRequest, action: &str) -> Result<HandlerResult, ActionError> {
        parent::handle_action(self, request, action)
    }

    /// allowedActions($limitToClass = null): keys lower-cased, numeric keys' values too; None
    /// when not an array. Err for the invalid `*` action.
    fn allowed_actions(&self, limit_to_class: Option<&str>) -> Result<Option<PhpArray>, String> {
        let actions = match limit_to_class {
            Some(c) => ConfigForClass::new(c).uninherited("allowed_actions"),
            None => self.config().get("allowed_actions", Exclude::NONE),
        };
        match actions {
            Some(ConfigValue::Array(a)) => {
                if a.get(&Key::Str("*".into())).is_some() || a.iter().any(|(k, _)| *k == Key::Str("*".into())) {
                    return Err("Invalid allowed_action '*'".into());
                }
                Ok(Some(lower_actions(&a)))
            }
            _ => Ok(None),
        }
    }

    /// hasAction($action): Err for an invalid allowed_actions
    fn has_action(&self, action: &str) -> Result<bool, String> {
        parent::has_action(self, action)
    }

    /// definingClassForAction($actionOrigCasing)
    fn defining_class_for_action(&self, action_orig_casing: &str) -> Option<String> {
        parent::defining_class_for_action(self, action_orig_casing)
    }

    /// checkAccessAction($action): Err for an invalid allowed_actions
    fn check_access_action(&mut self, action: &str) -> Result<bool, String> {
        let action_orig_casing = action;
        let action = action.to_lowercase();
        let mut is_allowed = false;
        let mut is_defined = false;
        // Get actions for this specific class (without inheritance)
        let defining_class = self.defining_class_for_action(action_orig_casing);
        let allowed_actions = self.allowed_actions(defining_class.as_deref())?;
        let test = allowed_actions.as_ref().and_then(|a| a.get(&Key::from_str_key(&action))).filter(|t| !t.is_null()).cloned();
        if let Some(test) = test {
            is_defined = true;
            if matches!(test, ConfigValue::Bool(true) | ConfigValue::Int(1)) || test.as_str() == Some("1") {
                // TRUE should always allow access
                is_allowed = true;
            } else if let Some(spec) = test.to_php_string().strip_prefix("->") {
                // Determined by custom method with "->" prefix
                let (method, arguments) = ClassInfo::parse_class_spec(spec);
                is_allowed = self.call_access_method(&method, &arguments);
            } else {
                // Value is a permission code to check the current member against
                is_allowed = self.permission_check(&test.to_php_string());
            }
        } else if let Some(a) = &allowed_actions {
            // numeric array notation (search for array value as action instead of key)
            if a.iter().find(|(_, v)| v.as_str() == Some(action.as_str())).is_some_and(|(k, _)| matches!(k, Key::Int(_))) {
                is_defined = true;
                is_allowed = true;
            }
        }
        // If we don't have a match in allowed_actions, whitelist the 'index' action as well as
        // undefined actions based on configuration
        if !is_defined && (action == "index" || action.is_empty() || action == "0") {
            is_allowed = true;
        }
        Ok(is_allowed)
    }

    /// httpError($errorCode, $errorMessage = null): the exception to throw
    fn http_error(&mut self, error_code: u16, error_message: Option<&str>) -> HTTPResponseException {
        self.extend_on_before_http_error(error_code, error_message);
        HTTPResponseException::new(ExceptionBody::Body(error_message), Some(error_code), None)
            .unwrap_or_else(|_| HTTPResponseException::new(ExceptionBody::Body(error_message), Some(500), None).unwrap())
    }

    /// getRequest()
    fn get_request(&self) -> &HTTPRequest {
        &self.state().request
    }

    /// setRequest(HTTPRequest $request)
    fn set_request(&mut self, request: HTTPRequest) {
        parent::set_request(self, request)
    }

    /// Link($action = null): url_segment joined with the action; None (with a warning) without one
    fn link(&self, action: Option<&str>) -> Option<String> {
        let url = self.config().get_string("url_segment").filter(|u| !u.is_empty() && u != "0");
        match url {
            Some(url) => {
                let mut link = Controller::join_links(&[&url, action.unwrap_or("")]);
                self.extend_update_link(&mut link, action);
                Some(link)
            }
            None => {
                eprintln!(
                    "[User Warning] Request handler {} does not have a url_segment defined. Relying on this link may be an application error",
                    self.class_name()
                );
                None
            }
        }
    }

    /// AbsoluteLink($action = '')
    fn absolute_link(&self, action: &str) -> Option<String> {
        let link = self.link(Some(action))?;
        Director::absolute_url(&link, Director::BASE)
    }

    /// redirect(string $url, int $code = 302)
    fn redirect(&mut self, url: &str, code: u16) -> HTTPResponse {
        parent::redirect(self, url, code)
    }

    /// getBackURL(): ?BackURL (or the X-Backurl header of an ajax request) when it is a site URL
    fn get_back_url(&self) -> Option<String> {
        let request = self.get_request();
        let mut back_url = request.request_var("BackURL").filter(|v| !v.is_empty()).map(PhpValue::to_php_string);
        // Fall back to X-Backurl header
        if back_url.is_none() && request.is_ajax() {
            back_url = request.get_header("X-Backurl").filter(|h| !h.is_empty() && *h != "0").map(str::to_string);
        }
        let back_url = back_url.filter(|b| !b.is_empty() && b != "0")?;
        Director::is_site_url(&back_url).then_some(back_url)
    }

    /// getReturnReferer()
    fn get_return_referer(&self) -> Option<String> {
        self.get_referer().filter(|r| !r.is_empty() && r != "0" && Director::is_site_url(r))
    }

    /// getReferer()
    fn get_referer(&self) -> Option<String> {
        self.get_request().get_header("Referer").map(str::to_string)
    }

    /// redirectBack(): ?BackURL, the referer or the base URL
    fn redirect_back(&mut self) -> HTTPResponse {
        let url = self.get_back_url().or_else(|| self.get_return_referer()).unwrap_or_else(Director::base_url);
        let url = Director::absolute_url(&url, Director::BASE).unwrap_or_default();
        self.redirect(&url, 302)
    }

    /// prepareDataForPjax(array $data)
    fn prepare_data_for_pjax(&self, data: &PhpValue) -> String {
        format!("<script type=\"application/json\">{}</script>", data.json_encode())
    }
}

/// RequestHandler's own implementations (`parent::…()` of an overriding handler)
pub mod parent {
    use super::*;

    /// handleRequest(HTTPRequest $request): Err for an error outside of the action handling
    /// ("I can't handle sub-URLs")
    pub fn handle_request<T: RequestHandler + ?Sized>(this: &mut T, request: &mut HTTPRequest) -> Result<HandlerResult, HTTPResponseException> {
        if this.state().broken_on_construct {
            panic!("parent::__construct() needs to be called on {}::__construct()", this.class_name());
        }
        this.set_request(request.clone());
        let Some((rule, action)) = this.find_action(request) else {
            // If nothing matches, return this object
            return Ok(HandlerResult::This);
        };
        let mut action = action;
        if action == "handleAction" {
            action = "$Action".into();
        }
        // Actions can reference URL parameters, eg, '$Action/$ID/$OtherID' => '$Action',
        if let Some(param) = action.strip_prefix('$') {
            action = request.latest_param(param).unwrap_or("").replace('-', "_");
        }
        if action.is_empty() || action == "0" {
            action = "index".into();
        }
        let class_message = this.class_message();
        let result = (|| -> Result<HandlerResult, ActionError> {
            // an InvalidArgumentException of allowedActions() is an uncaught error (500)
            let internal = |m: String| ActionError::Http(HTTPResponseException::new(ExceptionBody::Body(Some(&m)), Some(500), None).unwrap());
            if !this.has_action(&action).map_err(internal)? {
                return Err(this.http_error(404, Some(&format!("Action '{action}' isn't available {class_message}."))).into());
            }
            if !this.check_access_action(&action).map_err(internal)? || ["run", "doinit"].contains(&action.to_lowercase().as_str()) {
                return Err(this.http_error(403, Some(&format!("Action '{action}' isn't allowed {class_message}."))).into());
            }
            this.handle_action(request, &action)
        })();
        let result = match result {
            Ok(r) => r,
            Err(ActionError::Http(e)) => return Ok(HandlerResult::Response(e.into_response())),
            Err(ActionError::PermissionFailure(m)) => this.permission_failure(&m),
        };
        if let HandlerResult::Response(r) = &result {
            if r.is_error() {
                return Ok(result);
            }
        }
        // A returned RequestHandler handles the rest of the URL, unless the rule was empty
        let matched_rule_was_empty = request.is_empty_pattern(&rule);
        match result {
            HandlerResult::Handler(mut handler) if !matched_rule_was_empty => {
                let return_value = handler.handle_request(request)?;
                match return_value {
                    // Array results can be used to handle
                    HandlerResult::Array(a) if this.config().get_bool("customise_array_return_value") => Ok(this.customise(a)),
                    // the delegated handler itself
                    HandlerResult::This => Ok(HandlerResult::Handler(handler)),
                    r => Ok(r),
                }
            }
            r if request.all_parsed() => Ok(r),
            _ => Err(this.http_error(404, Some(&format!("I can't handle sub-URLs {class_message}.")))),
        }
    }

    /// handleAction($request, $action)
    pub fn handle_action<T: RequestHandler + ?Sized>(this: &mut T, request: &mut HTTPRequest, action: &str) -> Result<HandlerResult, ActionError> {
        if !this.has_method(action) {
            let mut r = HTTPResponse::create(&format!("Action '{action}' isn't available {}.", this.class_message()));
            let _ = r.set_status_code(404, None);
            return Ok(HandlerResult::Response(r));
        }
        if let Some(res) = this.extend_before_call_action_handler(request, action) {
            return Ok(res);
        }
        let action_res = this.call_action(action, request)?;
        if let Some(res) = this.extend_after_call_action_handler(request, action, &action_res) {
            return Ok(res);
        }
        Ok(action_res)
    }

    /// hasAction($action): Err for an invalid allowed_actions
    pub fn has_action<T: RequestHandler + ?Sized>(this: &T, action: &str) -> Result<bool, String> {
        if action == "index" {
            return Ok(true);
        }
        // Don't allow access to any non-public methods (inspect instance plus all extensions)
        if this.method_lookup(action).iter().any(|m| !m.public) {
            return Ok(false);
        }
        let action = action.to_lowercase();
        let actions = this.allowed_actions(None)?;
        // Check if the action is defined in the allowed actions of any ancestry class as either a
        // key or value (numeric actions are not searched for in the keys)
        if let Some(actions) = &actions {
            let is_key = !is_numeric(&action) && actions.get(&Key::from_str_key(&action)).is_some();
            let is_value = actions.iter().any(|(_, v)| v.as_str() == Some(action.as_str()));
            if is_key || is_value {
                return Ok(true);
            }
        }
        let actions_without_extra = this.config().uninherited("allowed_actions");
        if (actions.is_none() || actions_without_extra.as_ref().is_none_or(ConfigValue::is_empty))
            && !["run", "doinit"].contains(&action.as_str())
            && this.method_exists(&action)
        {
            return Ok(true);
        }
        Ok(false)
    }

    /// definingClassForAction($actionOrigCasing)
    pub fn defining_class_for_action<T: RequestHandler + ?Sized>(this: &T, action_orig_casing: &str) -> Option<String> {
        this.method_lookup(action_orig_casing).into_iter().next().map(|m| m.declaring_class)
    }

    /// redirect(string $url, int $code = 302)
    pub fn redirect<T: RequestHandler + ?Sized>(_this: &mut T, url: &str, code: u16) -> HTTPResponse {
        let url = Director::absolute_url(url, Director::BASE).unwrap_or_default();
        let mut response = HTTPResponse::create("");
        response.set_body(None);
        response.redirect(&url, code);
        response
    }

    /// setRequest(HTTPRequest $request)
    pub fn set_request<T: RequestHandler + ?Sized>(this: &mut T, request: HTTPRequest) {
        this.state_mut().request = request;
    }
}

#[cfg(test)]
mod routing_dump {
    use super::*;
    use serde_json::{json, Value};

    /// A handler with PHP's method table (ReflectionClass of the class and its extensions)
    struct Reflected {
        class: String,
        tables: Vec<serde_json::Map<String, Value>>,
        state: RequestHandlerState,
    }

    impl RequestHandler for Reflected {
        fn class_name(&self) -> String {
            self.class.clone()
        }
        fn state(&self) -> &RequestHandlerState {
            &self.state
        }
        fn state_mut(&mut self) -> &mut RequestHandlerState {
            &mut self.state
        }
        fn method_lookup(&self, name: &str) -> Vec<MethodInfo> {
            self.tables
                .iter()
                .filter_map(|t| t.get(&name.to_lowercase()))
                .map(|m| MethodInfo { public: m[0].as_bool().unwrap(), declaring_class: m[1].as_str().unwrap().to_string(), extension: m[2].as_bool().unwrap() })
                .collect()
        }
        fn call_action(&mut self, _action: &str, _request: &mut HTTPRequest) -> Result<HandlerResult, ActionError> {
            Ok(HandlerResult::Null)
        }
        fn permission_check(&self, _code: &str) -> bool {
            false
        }
    }

    /// tools/routing-compare.sh: the PHP dump's classes and URLs routed by RequestHandler
    #[test]
    #[ignore]
    fn dump_routing() {
        let (Ok(php), Ok(dump)) = (std::env::var("SS_ROUTING_PHP"), std::env::var("SS_ROUTING_DUMP")) else { return };
        let mut out = vec![];
        for line in std::fs::read_to_string(php).unwrap().lines().filter(|l| l.starts_with('[')) {
            let row: Value = serde_json::from_str(line).unwrap();
            let class = row[0].as_str().unwrap().to_string();
            let tables = row[1].as_array().unwrap().iter().map(|t| t.as_object().cloned().unwrap_or_default()).collect();
            let mut h = Reflected { class: class.clone(), tables, state: RequestHandlerState::default() };
            let mut res = vec![];
            for r in row[2].as_array().unwrap() {
                let u = r[0].as_str().unwrap();
                let mut req = HTTPRequest::new("GET", u, PhpValue::arr(), PhpValue::arr(), None);
                match h.find_action(&mut req) {
                    None => res.push(json!([u, null])),
                    Some((rule, action)) => {
                        let find = json!({"rule": rule, "action": action});
                        let mut action = action;
                        if action == "handleAction" {
                            action = "$Action".into();
                        }
                        if let Some(p) = action.strip_prefix('$') {
                            action = req.latest_param(p).unwrap_or("").replace('-', "_");
                        }
                        if action.is_empty() || action == "0" {
                            action = "index".into();
                        }
                        let has = match h.has_action(&action) {
                            Ok(b) => json!(b),
                            Err(e) => json!(format!("E:{e}")),
                        };
                        let acc = match h.check_access_action(&action) {
                            Ok(b) => json!(b),
                            Err(e) => json!(format!("E:{e}")),
                        };
                        res.push(json!([u, find, action, has, acc, req.all_parsed(), req.remaining(), req.is_empty_pattern(&rule)]));
                    }
                }
            }
            out.push(json!([class, row[1], res]).to_string());
        }
        std::fs::write(dump, out.join("\n") + "\n").unwrap();
    }
}
