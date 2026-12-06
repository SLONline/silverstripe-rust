//! `SilverStripe\Control\Director` – the URL helpers (host, protocol, base URL, absolute and
//! relative URLs) over the current request, the routing of a request by the `rules` config
//! (handleRequest()) and Director::test(): run a request through the application in-process
//! (the application registers its request handler at startup, `set_test_handler`).

use std::sync::OnceLock;

use super::request::HttpRequest;
use super::Response;

type Handler = Box<dyn Fn(&HttpRequest) -> Response + Send + Sync>;

static TEST_HANDLER: OnceLock<Handler> = OnceLock::new();

/// register the handler Director::test() uses (the HTTP application of the binary)
pub fn set_test_handler(f: impl Fn(&HttpRequest) -> Response + Send + Sync + 'static) {
    let _ = TEST_HANDLER.set(Box::new(f));
}

/// Director::test($url): a GET request without cookies (a new session, no member) on `host`
pub fn test(host: &str, url: &str) -> Option<Response> {
    let handler = TEST_HANDLER.get()?;
    let (path, query) = match url.split_once('?') {
        Some((p, q)) => (p.to_string(), Some(q.to_string())),
        None => (url.to_string(), None),
    };
    let path = if path.starts_with('/') { path } else { format!("/{path}") };
    let req = HttpRequest {
        method: "GET".into(),
        path,
        query,
        host: host.to_string(),
        headers: vec![("host".into(), host.to_string())],
        body: vec![],
        ip: "127.0.0.1".into(),
        scheme: String::new(),
    };
    let res = handler(&req);
    // the nested request shares the HTTPCacheControlMiddleware singleton: augmentState() disables the cache
    // (forced) for an error or a redirect
    if res.status >= 300 {
        super::http_cache_control_middleware::HTTPCacheControlMiddleware::disable_cache_forced();
    }
    Some(res)
}

/// Director::host() without a request host (CLI): no alternate_base_url / SS_BASE_URL and no `$_SERVER` host, so
/// `gethostname()`
pub fn cli_host() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname() NUL-terminates within it on success
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) } == 0;
    if !ok {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

use std::cell::RefCell;

use ::config::value::ConfigValue;

use super::controller::Controller;
use super::http_request::HTTPRequest;
use crate::core::config::config::Config;
use crate::core::environment::Environment;
use crate::core::injector::factory::InjectorValue;
use crate::core::injector::injector::Injector;
use crate::core::path::Path;
use crate::php_ops::parse_url;
use crate::php_serialize::PhpValue;

const CLASS: &str = "SilverStripe\\Control\\Director";

thread_local! {
    /// The HTTPRequest service of the Injector: the request being handled
    static CURRENT_REQUEST: RefCell<Option<HTTPRequest>> = const { RefCell::new(None) };
    /// Director::$current_page
    static CURRENT_PAGE: RefCell<Option<super::controller::CurrentController>> = const { RefCell::new(None) };
}

/// The Director service: its middlewares (`Director.Middlewares` of the Injector)
#[derive(Default)]
pub struct Director {
    /// The Director's middlewares.
    pub middleware: super::middleware::http_middleware_aware::HTTPMiddlewareAware,
}

/// A controller class the Director can create (`Injector::inst()->create($class)`)
pub type ControllerFactory = fn() -> Box<dyn super::request_handler::RequestHandler>;

static CONTROLLERS: std::sync::RwLock<Vec<(String, ControllerFactory)>> = std::sync::RwLock::new(Vec::new());

/// The Director rule a request matched
#[derive(Clone, Debug, PartialEq)]
pub enum RouteMatch {
    /// `'pattern' => '->url'` (or `['Redirect' => …]`)
    Redirect {
        /// the rule's URL pattern
        pattern: String,
        /// the redirect target
        url: String,
    },
    /// a controller with the arguments (controllerOptions merged with the URL params)
    Controller {
        /// the rule's URL pattern
        pattern: String,
        /// the controller class
        class: String,
        /// the arguments passed to the controller
        arguments: Vec<(String, String)>,
    },
}

impl Director {
    /// Director::BASE
    pub const BASE: &'static str = "BASE";
    /// Director::ROOT
    pub const ROOT: &'static str = "ROOT";
    /// Director::REQUEST
    pub const REQUEST: &'static str = "REQUEST";

    /// `Injector::inst()->registerService($request, HTTPRequest::class)`
    pub fn register_request(request: Option<HTTPRequest>) {
        CURRENT_REQUEST.with(|r| *r.borrow_mut() = request);
    }

    /// forceSSL($patterns, $secureDomain, $request): CanonicalURLMiddleware with ForceSSL, its redirect
    /// as an HTTPResponse_Exception
    pub fn force_ssl(
        patterns: Option<Vec<String>>,
        secure_domain: Option<&str>,
        request: Option<&HTTPRequest>,
    ) -> Result<(), super::http_response_exception::HTTPResponseException> {
        let mut handler = super::middleware::canonical_url_middleware::CanonicalURLMiddleware::singleton();
        handler.set_force_ssl(true);
        if let Some(p) = patterns.filter(|p| !p.is_empty()) {
            handler.set_force_ssl_patterns(p);
        }
        if let Some(d) = secure_domain.filter(|d| !d.is_empty()) {
            handler.set_force_ssl_domain(Some(d));
        }
        handler.throw_redirect_if_needed(request)
    }

    /// forceWWW($request)
    pub fn force_www(request: Option<&HTTPRequest>) -> Result<(), super::http_response_exception::HTTPResponseException> {
        let mut handler = super::middleware::canonical_url_middleware::CanonicalURLMiddleware::singleton();
        handler.set_force_www(true);
        handler.throw_redirect_if_needed(request)
    }

    /// The registered request (currentRequest() without one given)
    pub fn registered_request() -> Option<HTTPRequest> {
        CURRENT_REQUEST.with(|r| r.borrow().clone())
    }

    /// currentRequest($request = null)
    fn current_request(request: Option<&HTTPRequest>) -> Option<HTTPRequest> {
        request.cloned().or_else(Self::registered_request)
    }

    /// `Injector::inst()->convertServiceProperty($value)` of a config string
    fn convert(value: Option<ConfigValue>) -> Option<String> {
        let value = value.filter(|v| !v.is_empty())?;
        match Injector::inst().convert_service_property(&value) {
            Ok(InjectorValue::Value(v)) if !v.is_empty() => Some(v.to_php_string()),
            _ => None,
        }
    }

    fn config_value(name: &str, uninherited: bool) -> Option<String> {
        let config = Config::for_class(CLASS);
        let value = if uninherited { config.uninherited(name) } else { config.get(name, ::config::collections::config_collection_interface::Exclude::NONE) };
        Self::convert(value)
    }

    /// absoluteURL($url, $relativeParent = Director::BASE): None where PHP returns false
    pub fn absolute_url(url: &str, relative_parent: &str) -> Option<String> {
        // Check if there is already a protocol given
        if url.starts_with("http://") || url.starts_with("https://") {
            return Some(Controller::normalise_trailing_slash(url));
        }
        // Absolute urls without protocol are added
        if let Some(rest) = url.strip_prefix("//") {
            return Some(Controller::normalise_trailing_slash(&format!("{}{rest}", Self::protocol(None))));
        }
        let parent = if relative_parent == Self::ROOT || Self::is_root_relative_url(url) {
            Self::protocol_and_host(None)
        } else if relative_parent == Self::REQUEST {
            // REQUEST_URI: the request's URL
            let request = Self::current_request(None)?;
            let uri = format!("/{}x", request.get_url(true));
            match uri.rfind('/') {
                Some(0) | None => "/".to_string(),
                Some(i) => uri[..i].to_string(),
            }
        } else {
            Self::absolute_base_url()
        };
        let url = if url.is_empty() || url == "0" || url == "." || url == "./" { "/" } else { url };
        Some(Controller::join_links(&[&parent, url]))
    }

    /// parseHost($url): host[:port]
    fn parse_host(url: &str) -> Option<String> {
        let parsed = parse_url(url)?;
        let host = parsed.host.filter(|h| !h.is_empty() && h != "0")?;
        Some(match parsed.port.filter(|p| *p != 0) {
            Some(p) => format!("{host}:{p}"),
            None => host,
        })
    }

    /// validateUserAndPass($url): no backslashes in the user or password
    fn validate_user_and_pass(url: &str) -> bool {
        let Some(parsed) = parse_url(url) else { return true };
        let bad = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty() && s != "0" && s.contains('\\'));
        !(bad(&parsed.user) || bad(&parsed.pass))
    }

    /// host($request = null)
    pub fn host(request: Option<&HTTPRequest>) -> String {
        // Check if overridden by alternate_base_url
        if let Some(host) = Self::config_value("alternate_base_url", false).and_then(|u| Self::parse_host(&u)) {
            return host;
        }
        if let Some(host) = Self::current_request(request).and_then(|r| r.get_header("Host").filter(|h| !h.is_empty() && *h != "0").map(str::to_string)) {
            return host;
        }
        // Check base url
        if let Some(host) = Self::config_value("default_base_url", true).and_then(|u| Self::parse_host(&u)) {
            return host;
        }
        // Fail over to server_name (least reliable)
        cli_host()
    }

    /// port($request = null)
    pub fn port(request: Option<&HTTPRequest>) -> Option<u16> {
        parse_url(&Self::host(request)).and_then(|p| p.port).filter(|p| *p != 0)
    }

    /// hostName($request = null)
    pub fn host_name(request: Option<&HTTPRequest>) -> Option<String> {
        parse_url(&Self::protocol_and_host(request)).and_then(|p| p.host).filter(|h| !h.is_empty())
    }

    /// protocolAndHost($request = null)
    pub fn protocol_and_host(request: Option<&HTTPRequest>) -> String {
        format!("{}{}", Self::protocol(request), Self::host(request))
    }

    /// protocol($request = null)
    pub fn protocol(request: Option<&HTTPRequest>) -> &'static str {
        if Self::is_https(request) { "https://" } else { "http://" }
    }

    /// is_https($request = null)
    pub fn is_https(request: Option<&HTTPRequest>) -> bool {
        let scheme_of = |url: Option<String>| url.and_then(|u| parse_url(&u)).and_then(|p| p.scheme).filter(|s| !s.is_empty() && s != "0");
        if let Some(protocol) = scheme_of(Self::config_value("alternate_base_url", true)) {
            return protocol == "https";
        }
        if let Some(scheme) = Self::current_request(request).map(|r| r.get_scheme().to_string()).filter(|s| !s.is_empty() && s != "0") {
            return scheme == "https";
        }
        if let Some(protocol) = scheme_of(Self::config_value("default_base_url", true)) {
            return protocol == "https";
        }
        false
    }

    /// BASE_URL: the path of SS_BASE_URL (the web root is the base here)
    pub(crate) fn base_url_constant() -> String {
        match Environment::get_env("SS_BASE_URL") {
            Some(PhpValue::Str(u)) if !u.is_empty() => parse_url(&u).and_then(|p| p.path).unwrap_or_default().trim_end_matches('/').to_string(),
            _ => String::new(),
        }
    }

    /// baseURL()
    pub fn base_url() -> String {
        if let Some(alternate) = Self::config_value("alternate_base_url", false) {
            let path = parse_url(&alternate).and_then(|p| p.path).unwrap_or_default();
            return format!("{}/", path.trim_end_matches('/'));
        }
        format!("{}/", Self::base_url_constant().trim_end_matches('/'))
    }

    /// baseFolder()
    pub fn base_folder() -> String {
        Self::config_value("alternate_base_folder", true).unwrap_or_else(|| crate::default_base_path().to_string_lossy().into_owned())
    }

    /// publicDir(): PUBLIC_DIR (`public` when the project has one)
    pub fn public_dir() -> String {
        if std::path::Path::new(&crate::default_base_path()).join("public").is_dir() { "public".into() } else { String::new() }
    }

    /// publicFolder()
    pub fn public_folder() -> String {
        let folder = Self::base_folder();
        let public_dir = Self::public_dir();
        if public_dir.is_empty() {
            return folder;
        }
        Path::join(&[&folder, &public_dir]).unwrap_or(folder)
    }

    /// makeRelative($url)
    pub fn make_relative(url: &str) -> String {
        use std::sync::OnceLock;
        static SLASHES: OnceLock<regex::Regex> = OnceLock::new();
        static HOST: OnceLock<regex::Regex> = OnceLock::new();
        // Allow for the accidental inclusion whitespace and // in the URL
        let re = SLASHES.get_or_init(|| regex::Regex::new(r"([^:])//").unwrap());
        let mut url = re.replace_all(url.trim_matches(|c: char| " \t\n\r\0\u{0B}".contains(c)), "${1}/").into_owned();
        // If using a real url, remove protocol / hostname / auth / port
        let re = HOST.get_or_init(|| regex::Regex::new(r"(?is)^(https?:)?//([^/?#]*)(([/?#].*)?)$").unwrap());
        if let Some(c) = re.captures(&url) {
            url = c.get(3).map_or("", |m| m.as_str()).to_string();
        }
        // Empty case
        if url.trim_matches(['\\', '/']).is_empty() {
            return String::new();
        }
        // Remove base folder or url
        for base in [Self::public_folder(), Self::base_folder(), Self::base_url()] {
            let trimmed = base.trim_end_matches(['\\', '/']);
            let base = if trimmed.is_empty() || trimmed == "0" { base.as_str() } else { trimmed };
            if url.to_lowercase().starts_with(&base.to_lowercase()) {
                return url[base.len()..].trim_start_matches(['\\', '/']).to_string();
            }
        }
        url
    }

    /// is_absolute($path): a file system path from the root
    pub fn is_absolute(path: &str) -> bool {
        if path.is_empty() || path == "0" {
            return false;
        }
        if path.starts_with('/') || path.starts_with('\\') {
            return true;
        }
        let b = path.as_bytes();
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    }

    /// is_root_relative_url($url)
    pub fn is_root_relative_url(url: &str) -> bool {
        url.starts_with('/') && !url.starts_with("//")
    }

    /// is_absolute_url($url)
    pub fn is_absolute_url(url: &str) -> bool {
        let mut url = url.to_string();
        // Strip off the query and fragment parts of the URL before checking
        // (substr($url, 0, $pos - 1) drops the character before the `?` / `#` too)
        for sep in ['?', '#'] {
            if let Some(pos) = url.find(sep) {
                url = php_substr(&url, pos as i64 - 1);
            }
        }
        let colon = url.find(':');
        let slash = url.find('/');
        parse_url(&url).and_then(|p| p.host).is_some_and(|h| !h.is_empty() && h != "0")
            || leading_slashes(&url)
            || colon.is_some_and(|c| slash.is_none_or(|s| c < s))
    }

    /// is_relative_url($url)
    pub fn is_relative_url(url: &str) -> bool {
        !Self::is_absolute_url(url)
    }

    /// is_site_url($url) (no extension implements updateIsSiteUrl())
    pub fn is_site_url(url: &str) -> bool {
        if !Self::validate_user_and_pass(url) {
            return false;
        }
        if Self::parse_host(url).is_some_and(|h| h == Self::host(None)) {
            return true;
        }
        Self::is_relative_url(url)
    }

    /// getAbsFile($file)
    pub fn get_abs_file(file: &str) -> String {
        if Self::is_absolute(file) {
            return file.to_string();
        }
        if !Self::public_dir().is_empty() {
            if let Ok(path) = Path::join(&[&Self::public_folder(), file]) {
                if std::path::Path::new(&path).exists() {
                    return path;
                }
            }
        }
        Path::join(&[&Self::base_folder(), file]).unwrap_or_default()
    }

    /// fileExists($file): without the query string
    pub fn file_exists(file: &str) -> bool {
        let file = file.split('?').next().unwrap_or("");
        std::path::Path::new(&Self::get_abs_file(file)).exists()
    }

    /// absoluteBaseURL()
    pub fn absolute_base_url() -> String {
        let base = Self::absolute_url(&Self::base_url(), Self::ROOT).unwrap_or_default();
        Controller::normalise_trailing_slash(&base)
    }

    /// absoluteBaseURLWithAuth($request = null)
    pub fn absolute_base_url_with_auth(request: Option<&HTTPRequest>) -> String {
        let mut login = String::new();
        if let Some(r) = request {
            if let Some(user) = r.get_header("PHP_AUTH_USER").filter(|u| !u.is_empty() && *u != "0") {
                login = format!("{user}:{}@", r.get_header("PHP_AUTH_PW").unwrap_or(""));
            }
        }
        format!("{}{login}{}{}", Self::protocol(request), Self::host(request), Self::base_url())
    }

    /// is_ajax($request = null)
    pub fn is_ajax(request: Option<&HTTPRequest>) -> bool {
        Self::current_request(request).is_some_and(|r| r.is_ajax())
    }

    /// is_cli()
    pub fn is_cli() -> bool {
        Environment::is_cli()
    }

    /// get_environment_type(): the kernel's environment
    pub fn get_environment_type() -> String {
        match Environment::get_env("SS_ENVIRONMENT_TYPE") {
            Some(PhpValue::Str(s)) if !s.is_empty() => s,
            _ => "live".into(),
        }
    }

    /// isLive()
    pub fn is_live() -> bool {
        Self::get_environment_type() == "live"
    }

    /// isDev()
    pub fn is_dev() -> bool {
        Self::get_environment_type() == "dev"
    }

    /// isTest()
    pub fn is_test() -> bool {
        Self::get_environment_type() == "test"
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> Vec<(&'static str, &'static str)> {
        vec![
            ("absoluteBaseURL", "absoluteBaseURL"),
            ("baseURL", "baseURL"),
            ("isDev", "isDev"),
            ("isTest", "isTest"),
            ("isLive", "isLive"),
            ("is_ajax", "is_ajax"),
            ("isAjax", "is_ajax"),
            ("BaseHref", "absoluteBaseURL"),
        ]
    }
}

impl Director {
    /// get_current_page(): the page set with set_current_page(), else Controller::curr()
    pub fn get_current_page() -> Option<super::controller::CurrentController> {
        CURRENT_PAGE.with(|p| p.borrow().clone()).or_else(super::controller::Controller::curr)
    }

    /// set_current_page($page)
    pub fn set_current_page(page: Option<super::controller::CurrentController>) {
        CURRENT_PAGE.with(|p| *p.borrow_mut() = page);
    }

    /// Registers the controller of a class for the rules
    pub fn register_controller(class: &str, factory: ControllerFactory) {
        let mut c = CONTROLLERS.write().unwrap();
        c.retain(|(k, _)| !k.eq_ignore_ascii_case(class));
        c.push((class.to_string(), factory));
    }

    fn create_controller(class: &str) -> Option<Box<dyn super::request_handler::RequestHandler>> {
        let class = class.strip_prefix("%$").unwrap_or(class);
        // the class of the service spec (Injector::create() of a replaced class)
        let class = Injector::inst()
            .get_service_spec(class, true)
            .and_then(|spec| spec.get_str("class").map(|c| c.to_php_string()))
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| class.to_string());
        CONTROLLERS.read().unwrap().iter().find(|(k, _)| k.eq_ignore_ascii_case(&class)).map(|(_, f)| f())
    }

    /// The rules loop of handleRequest(): the first rule that matches (shifted off the request),
    /// with its options set as the route params
    pub fn route(request: &mut HTTPRequest) -> Option<RouteMatch> {
        let Some(ConfigValue::Array(rules)) = Config::for_class(CLASS).uninherited("rules") else { return None };
        for (pattern, controller_options) in rules.iter() {
            let pattern = pattern.as_string();
            // Match pattern (an empty result is no match: `[] == false`)
            let Some(arguments) = request.match_pattern(&pattern, true).filter(|a| !a.is_empty()) else { continue };
            // Normalise route rule
            let options: Vec<(String, String)> = match controller_options {
                ConfigValue::Array(a) => a.iter().map(|(k, v)| (k.as_string(), v.to_php_string())).collect(),
                v => {
                    let v = v.to_php_string();
                    match v.strip_prefix("->") {
                        Some(url) => vec![("Redirect".into(), url.to_string())],
                        None => vec![("Controller".into(), v)],
                    }
                }
            };
            request.set_route_params(options.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect());
            // controllerOptions provide some default arguments
            let mut merged = options.clone();
            for (k, v) in arguments {
                let v = v.unwrap_or_default();
                match merged.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => e.1 = v,
                    None => merged.push((k, v)),
                }
            }
            // Pop additional tokens from the tokenizer if necessary
            if let Some((_, n)) = options.iter().find(|(k, _)| k == "_PopTokeniser") {
                request.shift(n.parse::<usize>().unwrap_or(0));
            }
            let get = |k: &str| merged.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            if let Some(url) = get("Redirect") {
                return Some(RouteMatch::Redirect { pattern, url });
            }
            let class = get("Controller").unwrap_or_default();
            return Some(RouteMatch::Controller { pattern, class, arguments: merged });
        }
        None
    }

    /// handleRequest(HTTPRequest $request): the matched rule's redirect or controller, through the
    /// middlewares; 404 when no rule matches
    pub fn handle_request(&mut self, request: &mut HTTPRequest) -> super::http_response::HTTPResponse {
        use super::http_response::HTTPResponse;
        use super::request_handler::HandlerResult;
        Self::register_request(Some(request.clone()));
        let route = Self::route(request);
        let mut handler = |request: &mut HTTPRequest| -> HTTPResponse {
            match &route {
                None => {
                    let mut r = HTTPResponse::create("No URL rule was matched");
                    let _ = r.set_status_code(404, None);
                    r
                }
                Some(RouteMatch::Redirect { url, .. }) => {
                    let mut r = HTTPResponse::new(None, None, None, None).unwrap();
                    r.redirect(&Self::absolute_url(url, Self::BASE).unwrap_or_default(), 302);
                    r
                }
                Some(RouteMatch::Controller { class, .. }) => match Self::create_controller(class) {
                    None => {
                        let mut r = HTTPResponse::create(&format!("Class \"{class}\" does not exist"));
                        let _ = r.set_status_code(500, None);
                        r
                    }
                    Some(mut controller) => match controller.handle_request(request) {
                        Ok(HandlerResult::Response(r)) => r,
                        Ok(HandlerResult::Value(v)) => HTTPResponse::create(&v),
                        Ok(_) => HTTPResponse::new(None, None, None, None).unwrap(),
                        Err(e) => e.into_response(),
                    },
                },
            }
        };
        let response = self.middleware.call_middleware(request, &mut handler);
        Self::register_request(None);
        response
    }
}

/// The session Director::test() / mockRequest() give the request: `$_SESSION` as an array, or a
/// Session whose changes are written back after the request
pub enum MockSession<'a> {
    /// `$_SESSION` as an array.
    Array(PhpValue),
    /// A Session whose changes are written back after the request.
    Session(&'a mut super::session::Session),
}

impl Default for MockSession<'_> {
    fn default() -> Self {
        MockSession::Array(PhpValue::arr())
    }
}

/// The arguments of Director::test() / mockRequest() after `$url`
#[derive(Default)]
pub struct MockRequestArgs<'a> {
    /// `$postVars`
    pub post_vars: Vec<(String, String)>,
    /// `$session`
    pub session: MockSession<'a>,
    /// `$httpMethod`
    pub http_method: Option<String>,
    /// `$body`
    pub body: Option<Vec<u8>>,
    /// `$headers`
    pub headers: Vec<(String, String)>,
    /// `$cookies`
    pub cookies: Vec<(String, String)>,
}

impl Director {
    /// test($url, $postVars, $session, $httpMethod, $body, $headers, $cookies, &$request): the request
    /// through the application (Director::singleton()->handleRequest() with the middlewares; the
    /// binary's handler registered with `set_test_handler`). Returns the response and `$request`.
    pub fn test(url: &str, args: MockRequestArgs<'_>) -> (super::http_response::HTTPResponse, HTTPRequest) {
        Self::mock_request(|request| Self::handle_by_application(request), url, args)
    }

    /// mockRequest($callback, $url, ...): a request built from the arguments like the superglobals of
    /// a real one, `$callback` run with it; the environment is restored afterwards
    pub fn mock_request<R>(callback: impl FnOnce(&mut HTTPRequest) -> R, url: &str, args: MockRequestArgs<'_>) -> (R, HTTPRequest) {
        use super::http_request_builder::{HTTPRequestBuilder, Variables};
        // $kernel->nest() ... $kernel->activate(): of the kernel's state only the config is global here
        // (Versioned's reading mode belongs to the DataStore of the request)
        struct Unnest;
        impl Drop for Unnest {
            fn drop(&mut self) {
                Config::unnest();
            }
        }
        Config::nest();
        let _unnest = Unnest;

        // backup existing vars, and create new vars
        let existing_vars = Environment::get_variables();
        // `$_SERVER` of the current request: its headers and address
        let mut server: Vec<(String, String)> = vec![];
        if let Some(current) = Self::registered_request() {
            for (k, v) in current.get_headers() {
                let key = k.to_ascii_uppercase().replace('-', "_");
                match key.as_str() {
                    "CONTENT_TYPE" | "CONTENT_LENGTH" => server.push((key, v.clone())),
                    _ => server.push((format!("HTTP_{key}"), v.clone())),
                }
            }
            if let Some(ip) = current.get_ip() {
                server.push(("REMOTE_ADDR".into(), ip.to_string()));
            }
            if current.get_scheme() == "https" {
                server.push(("HTTPS".into(), "on".into()));
            }
        }
        let set_server = |server: &mut Vec<(String, String)>, k: &str, v: String| {
            server.retain(|(n, _)| n != k);
            server.push((k.to_string(), v));
        };

        // Default httpMethod
        let method = args.http_method.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| if args.post_vars.is_empty() { "GET".into() } else { "POST".into() });
        set_server(&mut server, "REQUEST_METHOD", method);
        let post = crate::php_ops::parse_str_pairs(&args.post_vars);

        // Setup session
        let (session_array, mut write_back) = match args.session {
            MockSession::Session(session) => {
                let all = session.get_all().clone();
                let all = if matches!(all, PhpValue::Array(ref a) if !a.is_empty()) { all } else { PhpValue::arr() };
                (all, Some(session))
            }
            MockSession::Array(a) => (if matches!(a, PhpValue::Array(ref x) if !x.is_empty()) { a } else { PhpValue::arr() }, None),
        };

        // Setup cookies
        let cookie_jar = super::cookie_jar::CookieJar::new(args.cookies.clone());
        let cookie = crate::php_ops::parse_str_pairs(&super::cookie_backend::CookieBackend::get_all(&cookie_jar, false));
        Config::for_class(super::cookie::CLASS).set("report_errors", ConfigValue::Bool(false));
        super::cookie::Cookie::set_inst(Box::new(cookie_jar));

        // Strip any hash
        let url = url.split('#').find(|p| !p.is_empty()).unwrap_or("").to_string();
        // Handle absolute URLs
        // If a port is mentioned in the absolute URL, be sure to add that into the HTTP host
        if let Some(host_port) = Self::parse_host(&url) {
            set_server(&mut server, "HTTP_HOST", host_port);
        }
        // Ensure URL is properly made relative.
        let mut url = Self::make_relative(&url);
        let get = match url.split_once('?') {
            Some((u, get_vars_encoded)) => {
                let get = super::request::HttpRequest { query: Some(get_vars_encoded.to_string()), ..Default::default() }.get_vars_array();
                url = u.to_string();
                get
            }
            None => PhpValue::arr(),
        };
        set_server(&mut server, "REQUEST_URI", format!("{}{}", Self::base_url(), url.trim_start_matches('/')));

        // Normalise vars
        let variables = HTTPRequestBuilder::clean_environment(Variables { server, get, post, files: PhpValue::arr(), cookie, request: PhpValue::arr() });

        // Create new request
        let mut request = HTTPRequestBuilder::create_from_variables(&variables, args.body.clone(), Some(url.trim_start_matches('/')));
        // new Session($variables['_SESSION'])
        let session = std::rc::Rc::new(std::cell::RefCell::new(super::session::Session::with_data(super::session::Session::save_path(), session_array.clone())));
        request.set_session(session.clone());
        for (k, v) in &args.headers {
            request.add_header(k, v);
        }

        // Normal request handling
        let result = callback(&mut request);

        // Restore state in reverse order to assignment
        if let Some(target) = write_back.as_deref_mut() {
            // `$_SESSION` after the request: the session's data
            if let PhpValue::Array(after) = session.borrow().get_all() {
                // Set new / updated keys
                for (key, value) in after {
                    let key = key_string(key);
                    target.set(&key, value.clone());
                }
                // Unset removed keys
                if let PhpValue::Array(before) = &session_array {
                    for (key, _) in before {
                        let key = key_string(key);
                        if !after.iter().any(|(k, _)| key_string(k) == key) {
                            target.clear(&key);
                        }
                    }
                }
            }
        }
        Environment::set_variables(existing_vars);
        (result, request)
    }

    /// Director::singleton()->handleRequest($request) of the application: the binary's handler with
    /// the request as the server receives it (the session data travels in a session of its own)
    fn handle_by_application(request: &mut HTTPRequest) -> super::http_response::HTTPResponse {
        use super::http_response::HTTPResponse;
        let Some(handler) = TEST_HANDLER.get() else {
            let mut r = HTTPResponse::create("No URL rule was matched");
            let _ = r.set_status_code(404, None);
            return r;
        };
        let query = super::http_build_query(request.get_vars());
        let mut headers: Vec<(String, String)> = request.get_headers().iter().filter(|(k, _)| k != "cookie").cloned().collect();
        let mut body = request.get_body().map(<[u8]>::to_vec).unwrap_or_default();
        if body.is_empty() && matches!(request.post_vars(), PhpValue::Array(a) if !a.is_empty()) {
            body = super::http_build_query(request.post_vars()).into_bytes();
            headers.push(("content-type".into(), "application/x-www-form-urlencoded".into()));
        }
        let mut cookies = super::cookie::Cookie::get_all(false);
        // `$_SESSION` of the request: stored under a session ID of its own for the handler
        let session = request.get_session().ok();
        let mut raw = HttpRequest {
            method: request.http_method().to_string(),
            path: format!("/{}", request.get_url(false).trim_start_matches('/')),
            query: (!query.is_empty()).then_some(query),
            host: request.get_header("host").unwrap_or("").to_string(),
            headers,
            body,
            ip: request.get_ip().unwrap_or("").to_string(),
            scheme: request.get_scheme().to_string(),
        };
        let mut session_id = None;
        if let Some(s) = &session {
            if s.borrow().has_data() {
                let mut store = super::session::Session::new(super::session::Session::save_path());
                if let PhpValue::Array(a) = s.borrow().get_all() {
                    for (k, v) in a {
                        store.set(&key_string(k), v.clone());
                    }
                }
                store.save(&raw);
                session_id = store.cookies.iter().find_map(|c| c.strip_prefix(&format!("{}=", super::session::SESSION_NAME)).and_then(|v| v.split(';').next()).map(str::to_string));
                if let Some(id) = &session_id {
                    cookies.retain(|(k, _)| k != super::session::SESSION_NAME);
                    cookies.push((super::session::SESSION_NAME.to_string(), id.clone()));
                }
            }
        }
        if !cookies.is_empty() {
            let header = cookies.iter().map(|(k, v)| format!("{k}={}", super::rawurlencode(v))).collect::<Vec<_>>().join("; ");
            raw.headers.push(("cookie".into(), header));
        }
        let response = handler(&raw);
        if let (Some(_), Some(s)) = (&session_id, &session) {
            // the session after the request, then its own store is removed
            let mut store = super::session::Session::new(super::session::Session::save_path());
            if store.init(&raw).is_ok() {
                let mut after = store.get_all().clone();
                after.remove("HTTP_USER_AGENT");
                *s.borrow_mut() = super::session::Session::with_data(super::session::Session::save_path(), after);
                store.destroy(false, None::<&HttpRequest>);
            }
        }
        let r = HTTPResponse::from_response(&response);
        // the nested request shares the HTTPCacheControlMiddleware singleton: augmentState() disables the
        // cache (forced) for an error or a redirect
        if response.status >= 300 {
            super::http_cache_control_middleware::HTTPCacheControlMiddleware::disable_cache_forced();
        }
        r
    }
}

/// an array key as a string
fn key_string(k: &crate::php_serialize::Key) -> String {
    match k {
        crate::php_serialize::Key::Str(s) => s.clone(),
        crate::php_serialize::Key::Int(i) => i.to_string(),
    }
}

/// substr($s, 0, $len) with PHP's negative length
fn php_substr(s: &str, len: i64) -> String {
    let n = s.len() as i64;
    let end = if len < 0 { (n + len).max(0) } else { len.min(n) };
    s.get(..end as usize).unwrap_or("").to_string()
}

/// `%^\s*(\\|/){2,}%`
fn leading_slashes(url: &str) -> bool {
    let rest = url.trim_start_matches(|c: char| " \t\n\r\u{0B}\u{0C}".contains(c));
    rest.chars().take_while(|c| *c == '/' || *c == '\\').count() >= 2
}

/// Director::is_relative_url()
pub fn is_relative_url(url: &str) -> bool {
    Director::is_relative_url(url)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Map, Value};

    use super::*;

    #[test]
    fn mock_request_builds_the_request() {
        let _lock = crate::core::config::config::Config::test_lock();
        let mut session = crate::control::session::Session::with_data(std::path::PathBuf::new(), PhpValue::arr());
        session.set("keep", PhpValue::Int(1));
        session.set("gone", PhpValue::Int(2));
        let args = MockRequestArgs {
            post_vars: vec![("a".into(), "1".into())],
            session: MockSession::Session(&mut session),
            headers: vec![("X-Test".into(), "yes".into())],
            cookies: vec![("c".into(), "v".into())],
            ..Default::default()
        };
        let (seen, request) = Director::mock_request(
            |r| {
                let s = r.get_session().unwrap();
                let mut s = s.borrow_mut();
                s.set("new", PhpValue::str("x"));
                s.clear("gone");
                (r.http_method().to_string(), r.get_url(false), r.get_var("q").cloned(), r.post_var("a").cloned(), r.get_header("x-test").map(str::to_string), r.get_host().map(str::to_string))
            },
            "http://example.test:8080/about-us/?q=1#frag",
            args,
        );
        assert_eq!(seen.0, "POST");
        assert_eq!(seen.1, "about-us");
        assert_eq!(seen.2, Some(PhpValue::str("1")));
        assert_eq!(seen.3, Some(PhpValue::str("1")));
        assert_eq!(seen.4.as_deref(), Some("yes"));
        assert_eq!(seen.5.as_deref(), Some("example.test:8080"));
        assert_eq!(request.get_url(false), "about-us");
        assert_eq!(session.get_int("keep"), Some(1));
        assert_eq!(session.get_str("new").as_deref(), Some("x"));
        assert!(session.get("gone").is_none());
        assert_eq!(crate::control::cookie::Cookie::get("c", false).as_deref(), Some("v"));
    }

    fn params_json(params: &super::super::http_request::Params) -> Value {
        if params.is_empty() {
            return json!([]);
        }
        Value::Object(params.iter().map(|(k, v)| (k.clone(), v.clone().map(Value::String).unwrap_or(Value::Null))).collect::<Map<_, _>>())
    }

    /// SS_CONTROL_URLS / SS_CONTROL_PATTERNS → SS_CONTROL_DUMP: the JSON lines of
    /// tools/control-compare/control.php
    #[test]
    #[ignore]
    fn dump_control() {
        let (Ok(urls), Ok(patterns), Ok(dump)) = (std::env::var("SS_CONTROL_URLS"), std::env::var("SS_CONTROL_PATTERNS"), std::env::var("SS_CONTROL_DUMP")) else { return };
        let mut req = HTTPRequest::new("GET", "some/page", PhpValue::Array(vec![]), PhpValue::Array(vec![]), None);
        req.add_header("Host", "localhost:8150");
        req.set_scheme("http");
        Director::register_request(Some(req));
        let patterns: Vec<String> = std::fs::read_to_string(patterns).unwrap().lines().map(str::to_string).collect();
        let mut out = vec![];
        let opt = |v: Option<String>| v.map(Value::String).unwrap_or(Value::Bool(false));
        for u in std::fs::read_to_string(urls).unwrap().lines() {
            let r = HTTPRequest::new("GET", u, PhpValue::Array(vec![]), PhpValue::Array(vec![]), None);
            let mut m = vec![];
            for p in &patterns {
                let mut r2 = HTTPRequest::new("GET", u, PhpValue::Array(vec![]), PhpValue::Array(vec![]), None);
                m.push(match r2.match_pattern(p, true) {
                    None => json!(false),
                    Some(res) => json!([params_json(&res), r2.remaining(), r2.all_parsed(), params_json(r2.all_params())]),
                });
            }
            let server: Vec<(String, String)> = [
                ("REQUEST_URI", u),
                ("REQUEST_METHOD", "get"),
                ("HTTP_X_REQUESTED_WITH", "XMLHttpRequest"),
                ("HTTP_ACCEPT_LANGUAGE", "sk"),
                ("HTTP_AUTHORIZATION", "Basic dXNlcjpwYXNz"),
                ("CONTENT_TYPE", "text/plain"),
                ("HTTPS", "off"),
                ("REMOTE_ADDR", "10.1.1.1"),
            ]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
            let vars = crate::control::http_request_builder::Variables { server, get: PhpValue::arr(), post: PhpValue::arr(), files: PhpValue::arr(), cookie: PhpValue::arr(), request: PhpValue::arr() };
            let b = crate::control::http_request_builder::HTTPRequestBuilder::create_from_variables(&vars, Some(vec![]), None);
            let headers: Map<String, Value> = b.get_headers().iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            let built = json!([b.get_url(true), b.http_method(), b.get_scheme(), b.get_ip(), headers]);
            let mut rr = HTTPRequest::new("GET", u, PhpValue::Array(vec![]), PhpValue::Array(vec![]), None);
            let route = match Director::route(&mut rr) {
                None => Value::Null,
                Some(RouteMatch::Redirect { pattern, url }) => json!([pattern, "Redirect", url, rr.remaining()]),
                Some(RouteMatch::Controller { pattern, class, arguments }) => json!([pattern, class, arguments, rr.remaining()]),
            };
            let pu = match parse_url(u) {
                None => json!(false),
                Some(p) => {
                    let mut o = Map::new();
                    for (k, v) in [("scheme", p.scheme), ("host", p.host), ("user", p.user), ("pass", p.pass), ("path", p.path), ("query", p.query), ("fragment", p.fragment)] {
                        if let Some(v) = v {
                            o.insert(k.into(), json!(v));
                        }
                    }
                    if let Some(port) = p.port {
                        o.insert("port".into(), json!(port));
                    }
                    if o.is_empty() { json!([]) } else { Value::Object(o) }
                }
            };
            out.push(
                json!([
                    u,
                    Director::is_absolute_url(u),
                    Director::is_relative_url(u),
                    Director::is_root_relative_url(u),
                    Director::is_site_url(u),
                    opt(Director::absolute_url(u, Director::BASE)),
                    opt(Director::absolute_url(u, Director::ROOT)),
                    Director::make_relative(u),
                    Controller::normalise_trailing_slash(u),
                    Controller::join_links(&["admin/pages", u]),
                    Controller::join_links(&[u, "edit?x=2"]),
                    pu,
                    r.get_url(false),
                    r.get_url(true),
                    r.get_extension(),
                    r.remaining(),
                    r.is_media(),
                    m,
                    built,
                    route,
                ])
                .to_string(),
            );
        }
        out.push(
            json!({"host": Director::host(None), "protocol": Director::protocol(None), "baseURL": Director::base_url(), "absoluteBaseURL": Director::absolute_base_url(), "hostName": Director::host_name(None), "port": Director::port(None), "publicFolder": Director::public_folder()})
                .to_string(),
        );
        std::fs::write(dump, out.join("\n") + "\n").unwrap();
    }
}
