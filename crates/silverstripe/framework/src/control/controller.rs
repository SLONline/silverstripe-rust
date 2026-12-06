//! `SilverStripe\Control\Controller` – a RequestHandler that renders its actions with templates:
//! init(), the controller stack (curr()), the response, `$Action_templates`, and the static URL
//! helpers (join_links(), normaliseTrailingSlash()).
//!
//! A controller implements `ControllerTrait` and puts `controller_overrides!()` in its
//! `impl RequestHandler` (the methods Controller overrides).

use super::director::Director;
use crate::core::config::config::Config;
use crate::php_ops::parse_str_pairs;
use crate::php_serialize::PhpValue;

use std::cell::RefCell;

use super::http_request::{HTTPRequest, Params};
use super::http_response::HTTPResponse;
use super::http_response_exception::HTTPResponseException;
use super::request_handler::{self, ActionError, HandlerResult, RequestHandler};
use crate::core::class_info::ClassInfo;

/// PHP class name of `Controller`.
pub const CLASS: &str = "SilverStripe\\Control\\Controller";

/// The properties of a Controller
#[derive(Clone, Debug)]
pub struct ControllerState {
    /// `$urlParams`: the URL parameters of the matched rule.
    pub url_params: Params,
    /// `$requestParams`: the request's GET/POST vars.
    pub request_params: PhpValue,
    /// `$action`: the action being handled.
    pub action: Option<String>,
    /// `$templates`: action => template names
    pub templates: Vec<(String, Vec<String>)>,
    /// `$template` (ModelData)
    pub template: Option<Vec<String>>,
    /// `$response`: the response being built.
    pub response: HTTPResponse,
    /// `$baseInitCalled`: whether `Controller::init()` ran (parent::init() was called).
    pub base_init_called: bool,
}

impl Default for ControllerState {
    /// __construct(): an empty response
    fn default() -> ControllerState {
        ControllerState {
            url_params: vec![],
            request_params: PhpValue::arr(),
            action: None,
            templates: vec![],
            template: None,
            response: HTTPResponse::new(None, None, None, None).unwrap(),
            base_init_called: false,
        }
    }
}

/// An entry of `Controller::$controller_stack`
#[derive(Clone, Debug)]
pub struct CurrentController {
    /// The controller's class name.
    pub class: String,
    /// The request the controller handles.
    pub request: HTTPRequest,
}

thread_local! {
    static CONTROLLER_STACK: RefCell<Vec<CurrentController>> = const { RefCell::new(vec![]) };
}

/// strtok($class, '_')
fn strtok_underscore(class: &str) -> &str {
    class.trim_start_matches('_').split('_').next().unwrap_or("")
}

/// The class and its parents, from the class up to (not including) `stop`
fn classes_up_to(class: &str, stop: &str) -> Vec<String> {
    ClassInfo::ancestry(class).into_iter().rev().map(|(_, c)| c).take_while(|c| c != stop).collect()
}

/// The behaviour of `SilverStripe\Control\Controller`, implemented by each controller on top of `RequestHandler`.
pub trait ControllerTrait: RequestHandler {
    /// The controller properties of this object.
    fn controller(&self) -> &ControllerState;

    /// Mutable access to the controller properties.
    fn controller_mut(&mut self) -> &mut ControllerState;

    /// init(): a subclass calls parent::init()
    fn init(&mut self) {
        self.controller_mut().base_init_called = true;
    }

    /// extend('onBeforeInit')
    fn extend_on_before_init(&mut self) {}

    /// extend('onAfterInit')
    fn extend_on_after_init(&mut self) {}

    /// TemplateEngine::hasTemplate($templates)
    fn has_template(&self, templates: &[String]) -> bool;

    /// SSViewer::create($templates)->process($this or $this->customise($data))
    fn process_viewer(&mut self, templates: &[String], customised: Option<PhpValue>) -> String;

    /// ContentNegotiator::process($response)
    fn content_negotiate(&mut self) {}

    /// `$this->can{$perm}($member)` when the method exists
    fn call_can(&mut self, _method: &str) -> Option<bool> {
        None
    }

    /// doInit(): init() with the extension hooks; a warning when init() didn't call parent::init()
    fn do_init(&mut self) {
        self.extend_on_before_init();
        self.controller_mut().base_init_called = false;
        self.init();
        if !self.controller().base_init_called {
            eprintln!(
                "[User Warning] init() method on class '{}' doesn't call Controller::init().Make sure that you have parent::init() included.",
                self.class_name()
            );
        }
        self.extend_on_after_init();
    }

    /// beforeHandleRequest($request)
    fn before_handle_request(&mut self, request: &HTTPRequest) {
        self.set_request(request.clone());
        self.push_current();
        self.set_response(HTTPResponse::new(None, None, None, None).unwrap());
        self.do_init();
    }

    /// afterHandleRequest()
    fn after_handle_request(&mut self) {
        self.pop_current();
    }

    /// prepareResponse($response): a string becomes the body, a response replaces ours, a
    /// controller is rendered with its viewer
    fn prepare_response(&mut self, response: HandlerResult) {
        match response {
            HandlerResult::Response(r) => self.set_response(r),
            HandlerResult::This => {
                let action = self.get_action();
                let body = self.process_viewer(&self.get_viewer(action.as_deref()), None);
                self.get_response_mut().set_body(Some(&body));
            }
            HandlerResult::Handler(mut h) => {
                let action = self.get_action();
                let body = h.get_viewer_process(action.as_deref()).unwrap_or_default();
                self.get_response_mut().set_body(Some(&body));
            }
            HandlerResult::Value(v) => {
                self.get_response_mut().set_body(Some(&v));
            }
            HandlerResult::Null => {
                self.get_response_mut().set_body(None);
            }
            HandlerResult::Array(a) => {
                self.get_response_mut().set_body(Some(&a.to_php_string()));
            }
        }
        // deal with content if appropriate
        self.content_negotiate();
    }

    /// setURLParams($urlParams)
    fn set_url_params(&mut self, url_params: Params) {
        self.controller_mut().url_params = url_params;
    }

    /// getURLParams()
    fn get_url_params(&self) -> &Params {
        &self.controller().url_params
    }

    /// getResponse()
    fn get_response(&self) -> &HTTPResponse {
        &self.controller().response
    }

    /// `getResponse()`, mutably.
    fn get_response_mut(&mut self) -> &mut HTTPResponse {
        &mut self.controller_mut().response
    }

    /// setResponse(HTTPResponse $response)
    fn set_response(&mut self, response: HTTPResponse) {
        self.controller_mut().response = response;
    }

    /// defaultAction($action)
    fn default_action(&mut self, action: Option<&str>) -> String {
        let templates = self.get_viewer(action);
        self.process_viewer(&templates, None)
    }

    /// getAction()
    fn get_action(&self) -> Option<String> {
        self.controller().action.clone()
    }

    /// getViewer($action): the templates of the action (hard-coded, or `Class_action` then
    /// `Class` up the class hierarchy)
    fn get_viewer(&self, action: Option<&str>) -> Vec<String> {
        let key = action.unwrap_or("");
        let state = self.controller();
        let hard = |k: &str| state.templates.iter().find(|(a, t)| a == k && !t.is_empty()).map(|(_, t)| t.clone());
        if let Some(t) = hard(key).or_else(|| hard("index")) {
            return t;
        }
        if let Some(t) = state.template.clone().filter(|t| !t.is_empty()) {
            return t;
        }
        let mut action_templates = vec![];
        let mut class_templates = vec![];
        for parent_class in classes_up_to(&self.class_name(), request_handler::CLASS) {
            // _action templates have higher priority
            if let Some(a) = action.filter(|a| !a.is_empty() && *a != "0" && *a != "index") {
                action_templates.push(format!("{}_{a}", strtok_underscore(&parent_class)));
            }
            class_templates.push(strtok_underscore(&parent_class).to_string());
        }
        let mut templates: Vec<String> = vec![];
        for t in action_templates.into_iter().chain(class_templates) {
            if !templates.contains(&t) {
                templates.push(t);
            }
        }
        templates
    }

    /// removeAction($fullURL, $action = null)
    fn remove_action(&self, full_url: &str, action: Option<&str>) -> String {
        let action = action.filter(|a| !a.is_empty()).map(str::to_string).or_else(|| self.get_action()).unwrap_or_default();
        match full_url.find(&action) {
            Some(pos) => full_url[..pos].to_string(),
            None => full_url.to_string(),
        }
    }

    /// hasActionTemplate($action)
    fn has_action_template(&self, action: &str) -> bool {
        if self.controller().templates.iter().any(|(a, _)| a == action) {
            return true;
        }
        let templates: Vec<String> = classes_up_to(&self.class_name(), CLASS).iter().map(|c| format!("{}_{action}", strtok_underscore(c))).collect();
        self.has_template(&templates)
    }

    /// renderWith($template, $customFields = []): the templates with this controller's engine
    fn render_with(&mut self, templates: &[String], custom_fields: Option<PhpValue>) -> String {
        self.process_viewer(templates, custom_fields.filter(|c| !c.is_empty()))
    }

    /// render($params = null)
    fn render(&mut self, params: Option<PhpValue>) -> String {
        let action = self.get_action();
        let templates = self.get_viewer(action.as_deref());
        self.process_viewer(&templates, params.filter(|p| !p.is_empty()))
    }

    /// can($perm, $member = null): `can{$perm}()` when the controller has it, otherwise true
    fn can(&mut self, perm: &[&str]) -> bool {
        perm.iter().all(|p| self.call_can(&format!("can{p}")).unwrap_or(true))
    }

    /// pushCurrent()
    fn push_current(&mut self) {
        let current = CurrentController { class: self.class_name(), request: self.get_request().clone() };
        CONTROLLER_STACK.with(|s| s.borrow_mut().insert(0, current));
    }

    /// popCurrent(): a warning when this controller is not at the top of the stack
    fn pop_current(&mut self) {
        let class = self.class_name();
        CONTROLLER_STACK.with(|s| {
            let mut s = s.borrow_mut();
            if s.first().is_some_and(|c| c.class == class) {
                s.remove(0);
            } else {
                eprintln!("[User Warning] popCurrent called on {class} controller, but it wasn't at the top of the stack");
            }
        });
    }

    /// redirectedTo()
    fn redirected_to(&self) -> bool {
        self.get_response().get_header("Location").is_some_and(|l| !l.is_empty() && l != "0")
    }
}

/// Controller's overrides of RequestHandler methods
pub mod overrides {
    use super::*;

    /// setRequest(): the URL params follow the request
    pub fn set_request<T: ControllerTrait + ?Sized>(this: &mut T, request: HTTPRequest) {
        request_handler::parent::set_request(this, request);
        let params = this.get_request().all_params().clone();
        this.set_url_params(params);
    }

    /// handleRequest(HTTPRequest $request): the response (Err: an HTTPResponse_Exception that
    /// RequestHandler::handleRequest() didn't catch)
    pub fn handle_request<T: ControllerTrait + ?Sized>(this: &mut T, request: &mut HTTPRequest) -> Result<HTTPResponse, HTTPResponseException> {
        this.before_handle_request(request);
        if !this.get_response().is_finished() {
            let response = request_handler::parent::handle_request(this, request)?;
            this.prepare_response(response);
        }
        this.after_handle_request();
        Ok(this.get_response().clone())
    }

    /// handleAction($request, $action): an array result is rendered with the action's templates;
    /// an action without a method renders its template
    pub fn handle_action<T: ControllerTrait + ?Sized>(this: &mut T, request: &mut HTTPRequest, action: &str) -> Result<HandlerResult, ActionError> {
        for (k, v) in request.latest_params().clone() {
            let state = this.controller_mut();
            let truthy = v.as_deref().is_some_and(|v| !v.is_empty() && v != "0");
            match state.url_params.iter_mut().find(|(n, _)| *n == k) {
                Some(p) if truthy || p.1.is_none() => p.1 = v,
                Some(_) => {}
                None => state.url_params.push((k, v)),
            }
        }
        this.controller_mut().action = Some(action.to_string());
        this.controller_mut().request_params = request.request_vars();
        if this.has_method(action) {
            let result = request_handler::parent::handle_action(this, request, action)?;
            // If the action returns an array, customise with it before rendering the template
            return Ok(match result {
                HandlerResult::Array(a) => {
                    let templates = this.get_viewer(Some(action));
                    HandlerResult::Value(this.process_viewer(&templates, Some(a)))
                }
                r => r,
            });
        }
        // Fall back to index action with before/after handlers
        if let Some(r) = this.extend_before_call_action_handler(request, action) {
            return Ok(r);
        }
        let templates = this.get_viewer(Some(action));
        let result = HandlerResult::Value(this.process_viewer(&templates, None));
        if let Some(r) = this.extend_after_call_action_handler(request, action, &result) {
            return Ok(r);
        }
        Ok(result)
    }

    /// hasAction($action): also an action with a template
    pub fn has_action<T: ControllerTrait + ?Sized>(this: &T, action: &str) -> Result<bool, String> {
        Ok(request_handler::parent::has_action(this, action)? || this.has_action_template(action))
    }

    /// definingClassForAction($action): also the class of an action template
    pub fn defining_class_for_action<T: ControllerTrait + ?Sized>(this: &T, action: &str) -> Option<String> {
        if let Some(c) = request_handler::parent::defining_class_for_action(this, action) {
            return Some(c);
        }
        classes_up_to(&this.class_name(), request_handler::CLASS)
            .into_iter()
            .find(|c| this.has_template(&[format!("{}_{action}", strtok_underscore(c))]))
    }

    /// redirect(string $url, int $code = 302): a second redirect elsewhere is refused (warning)
    pub fn redirect<T: ControllerTrait + ?Sized>(this: &mut T, url: &str, code: u16) -> HTTPResponse {
        let location = this.get_response().get_header("Location").map(str::to_string);
        if let Some(l) = location.filter(|l| !l.is_empty() && l != "0" && l != url) {
            eprintln!("[User Warning] Already directed to {l}; now trying to direct to {url}");
            return this.get_response().clone();
        }
        let response = request_handler::parent::redirect(this, url, code);
        this.set_response(response.clone());
        response
    }
}

/// The RequestHandler methods a Controller overrides, for `impl RequestHandler for …`
#[macro_export]
macro_rules! controller_overrides {
    () => {
        fn set_request(&mut self, request: $crate::control::http_request::HTTPRequest) {
            $crate::control::controller::overrides::set_request(self, request)
        }
        fn handle_request(
            &mut self,
            request: &mut $crate::control::http_request::HTTPRequest,
        ) -> Result<$crate::control::request_handler::HandlerResult, $crate::control::http_response_exception::HTTPResponseException> {
            $crate::control::controller::overrides::handle_request(self, request).map($crate::control::request_handler::HandlerResult::Response)
        }
        fn handle_action(
            &mut self,
            request: &mut $crate::control::http_request::HTTPRequest,
            action: &str,
        ) -> Result<$crate::control::request_handler::HandlerResult, $crate::control::request_handler::ActionError> {
            $crate::control::controller::overrides::handle_action(self, request, action)
        }
        fn has_action(&self, action: &str) -> Result<bool, String> {
            $crate::control::controller::overrides::has_action(self, action)
        }
        fn defining_class_for_action(&self, action: &str) -> Option<String> {
            $crate::control::controller::overrides::defining_class_for_action(self, action)
        }
        fn redirect(&mut self, url: &str, code: u16) -> $crate::control::http_response::HTTPResponse {
            $crate::control::controller::overrides::redirect(self, url, code)
        }
        fn get_viewer_process(&mut self, action: Option<&str>) -> Option<String> {
            let templates = $crate::control::controller::ControllerTrait::get_viewer(self, action);
            Some($crate::control::controller::ControllerTrait::process_viewer(self, &templates, None))
        }
    };
}

/// `SilverStripe\Control\Controller` (static API: the controller stack and URL helpers).
pub struct Controller;

impl Controller {
    /// curr(): the controller at the top of the stack
    pub fn curr() -> Option<CurrentController> {
        CONTROLLER_STACK.with(|s| s.borrow().first().cloned())
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> Vec<(&'static str, &'static str)> {
        vec![("CurrentPage", "curr")]
    }

    /// join_links(...$args): the paths joined, query strings merged (parse_str + array_merge),
    /// the last fragment kept
    pub fn join_links(args: &[&str]) -> String {
        let mut result = String::new();
        let mut queryargs = PhpValue::Array(vec![]);
        let mut fragment: Option<String> = None;
        for arg in args {
            let mut arg = arg.to_string();
            // Find fragment identifier - keep the last one
            if let Some((a, f)) = arg.clone().split_once('#') {
                arg = a.to_string();
                fragment = Some(f.to_string());
            }
            // Find querystrings
            if let Some((a, suffix)) = arg.clone().split_once('?') {
                arg = a.to_string();
                let local = parse_str_pairs(&super::parse_query_pairs(suffix));
                queryargs = queryargs.merge(&local);
            }
            // Join paths together
            if !arg.is_empty() && arg != "0" || arg == "0" {
                if !result.is_empty() && result != "0" && !result.ends_with('/') && !arg.starts_with('/') {
                    result.push('/');
                    result.push_str(&arg);
                } else if result.ends_with('/') && arg.starts_with('/') {
                    result.push_str(arg.trim_start_matches('/'));
                } else {
                    result.push_str(&arg);
                }
            }
        }
        let mut result = Self::normalise_trailing_slash(&result);
        if matches!(&queryargs, PhpValue::Array(a) if !a.is_empty()) {
            result.push('?');
            result.push_str(&super::http_build_query(&queryargs));
        }
        if let Some(f) = fragment.filter(|f| !f.is_empty() && f != "0") {
            result.push('#');
            result.push_str(&f);
        }
        result
    }

    /// normaliseTrailingSlash($url): site URLs without a file extension get (or lose) the
    /// trailing slash by `add_trailing_slash`
    pub fn normalise_trailing_slash(url: &str) -> String {
        // Do not normalise external urls
        if !Director::is_site_url(url) {
            return url.to_string();
        }
        let mut url = url.to_string();
        let mut fragment = None;
        let mut querystring = None;
        if let Some((u, f)) = url.clone().split_once('#') {
            url = u.to_string();
            fragment = Some(f.to_string());
        }
        if let Some((u, q)) = url.clone().split_once('?') {
            url = u.to_string();
            querystring = Some(q.to_string());
        }
        // Do not modify files
        let extension = path_extension(&Director::make_relative(&url));
        if extension.is_empty() || extension == "0" {
            let should_have_trailing_slash = Config::for_class(CLASS).uninherited("add_trailing_slash").is_some_and(|v| !v.is_empty());
            if should_have_trailing_slash && !url.ends_with('/') {
                url.push('/');
            } else if !should_have_trailing_slash {
                url = url.trim_end_matches('/').to_string();
            }
            // Ensure relative root URLs are represented with a slash
            if url.is_empty() {
                url = "/".into();
            }
        }
        if let Some(q) = querystring.filter(|q| !q.is_empty() && q != "0") {
            url.push('?');
            url.push_str(&q);
        }
        if let Some(f) = fragment.filter(|f| !f.is_empty() && f != "0") {
            url.push('#');
            url.push_str(&f);
        }
        url
    }
}

/// pathinfo($path, PATHINFO_EXTENSION)
fn path_extension(path: &str) -> String {
    let base = path.trim_end_matches('/');
    let base = base.rsplit('/').next().unwrap_or("");
    base.rfind('.').map_or(String::new(), |i| base[i + 1..].to_string())
}

#[cfg(test)]
mod controller_tests {
    use super::*;
    use crate::control::request_handler::{MethodInfo, RequestHandlerState};

    /// a Security-like controller: `login` returns a string, `logout` an array (rendered with
    /// the templates), templates exist for `Security_lostpassword`
    struct Toy {
        state: RequestHandlerState,
        controller: ControllerState,
        inits: usize,
    }

    impl RequestHandler for Toy {
        crate::controller_overrides!();
        fn class_name(&self) -> String {
            "SilverStripe\\Security\\Security".into()
        }
        fn state(&self) -> &RequestHandlerState {
            &self.state
        }
        fn state_mut(&mut self) -> &mut RequestHandlerState {
            &mut self.state
        }
        fn method_lookup(&self, name: &str) -> Vec<MethodInfo> {
            match name.to_lowercase().as_str() {
                "login" | "logout" => vec![MethodInfo { public: true, extension: false, declaring_class: self.class_name() }],
                _ => vec![],
            }
        }
        fn call_action(&mut self, action: &str, _request: &mut HTTPRequest) -> Result<HandlerResult, ActionError> {
            Ok(match action {
                "login" => HandlerResult::Value(format!("login:{}", self.get_url_params().iter().map(|(k, v)| format!("{k}={}", v.as_deref().unwrap_or("-"))).collect::<Vec<_>>().join(","))),
                _ => HandlerResult::Array(PhpValue::arr()),
            })
        }
        fn permission_check(&self, _code: &str) -> bool {
            false
        }
    }

    impl ControllerTrait for Toy {
        fn controller(&self) -> &ControllerState {
            &self.controller
        }
        fn controller_mut(&mut self) -> &mut ControllerState {
            &mut self.controller
        }
        fn init(&mut self) {
            self.inits += 1;
            self.controller_mut().base_init_called = true;
        }
        fn has_template(&self, templates: &[String]) -> bool {
            templates.iter().any(|t| t == "SilverStripe\\Security\\Security_lostpassword")
        }
        fn process_viewer(&mut self, templates: &[String], customised: Option<PhpValue>) -> String {
            format!("{}{}", templates[0], if customised.is_some() { "+data" } else { "" })
        }
    }

    fn run(url: &str) -> HTTPResponse {
        let mut c = Toy { state: RequestHandlerState::default(), controller: ControllerState::default(), inits: 0 };
        let mut req = HTTPRequest::new("GET", url, PhpValue::arr(), PhpValue::arr(), None);
        let r = match c.handle_request(&mut req) {
            Ok(HandlerResult::Response(r)) => r,
            other => panic!("{other:?}"),
        };
        assert_eq!(c.inits, 1);
        assert!(Controller::curr().is_none());
        r
    }

    #[test]
    fn actions_templates_and_errors() {
        assert_eq!(run("login/5").get_body(), Some("login:Action=login,ID=5,OtherID=-"));
        assert_eq!(run("logout").get_body(), Some("SilverStripe\\Security\\Security_logout+data"));
        assert_eq!(run("lostpassword").get_body(), Some("SilverStripe\\Security\\Security_lostpassword"));
        let r = run("nope");
        assert_eq!(r.get_status_code(), 404);
        let on = if Director::is_live() { "on this handler".to_string() } else { "on class SilverStripe\\Security\\Security".to_string() };
        assert_eq!(r.get_body().unwrap(), format!("Action 'nope' isn't available {on}."));
        let r = run("doInit");
        assert_eq!(r.get_status_code(), 404);
        assert_eq!(run("").get_body(), Some("SilverStripe\\Security\\Security"));
    }
}
