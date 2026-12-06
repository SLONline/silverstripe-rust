//! SilverStripe\Control\Middleware\CanonicalURLMiddleware – redirects to the canonical URL of the request:
//! https (ForceSSL), `www.` (ForceWWW) and the trailing slash of `Controller.add_trailing_slash`

use super::http_middleware::{Delegate, HTTPMiddleware};
use crate::control::controller::Controller;
use crate::control::director::Director;
use crate::control::http_request::HTTPRequest;
use crate::control::http_response::HTTPResponse;
use crate::control::http_response_exception::{ExceptionBody, HTTPResponseException};
use crate::core::config::config::Config;
use crate::core::environment::Environment;
use crate::core::kernel::{DEV, LIVE, TEST};
use ::config::value::ConfigValue;

/// PHP class name of `CanonicalURLMiddleware`.
pub const CLASS: &str = "SilverStripe\\Control\\Middleware\\CanonicalURLMiddleware";

/// `$enabledEnvs`: a boolean or the environment types
#[derive(Clone, Debug, PartialEq)]
pub enum EnabledEnvs {
    /// `true` / `false`: enabled in every / no environment.
    Bool(bool),
    /// The environment types (`dev`, `test`, `live`) it is enabled in.
    List(Vec<String>),
}

#[derive(Clone, Debug)]
/// `SilverStripe\Control\Middleware\CanonicalURLMiddleware`.
pub struct CanonicalURLMiddleware {
    enforce_trailing_slash_config: bool,
    enforce_trailing_slash_config_ignore_paths: Vec<String>,
    enforce_trailing_slash_config_ignore_user_agents: Vec<String>,
    force_www: bool,
    force_ssl: bool,
    force_basic_auth_to_ssl: Option<bool>,
    redirect_type: u16,
    enabled_envs: EnabledEnvs,
    force_ssl_patterns: Vec<String>,
    force_ssl_domain: Option<String>,
    /// `Environment::getEnv('REQUEST_URI')` of this request (None: read from Environment)
    pub request_uri: Option<String>,
}

impl Default for CanonicalURLMiddleware {
    fn default() -> Self {
        CanonicalURLMiddleware {
            enforce_trailing_slash_config: true,
            enforce_trailing_slash_config_ignore_paths: vec!["admin/".into(), "dev/".into()],
            enforce_trailing_slash_config_ignore_user_agents: vec![],
            force_www: false,
            force_ssl: false,
            force_basic_auth_to_ssl: None,
            redirect_type: 301,
            enabled_envs: EnabledEnvs::List(vec![DEV.into(), TEST.into(), LIVE.into()]),
            force_ssl_patterns: vec![],
            force_ssl_domain: None,
            request_uri: None,
        }
    }
}

fn strings(v: &ConfigValue) -> Vec<String> {
    match v.as_array() {
        Some(a) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
        None if v.is_null() => vec![],
        None => vec![v.to_php_string()],
    }
}

/// preg_match() of a delimited PCRE pattern (`/…/flags`, `#…#i`)
fn preg_match(pattern: &str, subject: &str) -> bool {
    let Some(delim) = pattern.chars().next() else { return false };
    let end = match delim {
        '(' => ')',
        '{' => '}',
        '[' => ']',
        '<' => '>',
        c => c,
    };
    let Some(close) = pattern.rfind(end).filter(|&i| i > 0) else { return false };
    let body = &pattern[delim.len_utf8()..close];
    let flags: String = pattern[close + end.len_utf8()..].chars().filter(|c| "imsx".contains(*c)).collect();
    let re = if flags.is_empty() { body.to_string() } else { format!("(?{flags}){body}") };
    regex::Regex::new(&re).is_ok_and(|re| re.is_match(subject))
}

impl CanonicalURLMiddleware {
    /// Injector::inst()->get(CanonicalURLMiddleware::class): the defaults with the service's properties
    pub fn singleton() -> Self {
        let mut m = Self::default();
        let injector = crate::core::injector::injector::Injector::inst();
        let prop = |name: &str| injector.get_service_property(CLASS, name);
        if let Some(v) = prop("EnforceTrailingSlashConfig") {
            m.enforce_trailing_slash_config = !v.is_empty();
        }
        if let Some(v) = prop("EnforceTrailingSlashConfigIgnorePaths") {
            m.enforce_trailing_slash_config_ignore_paths = strings(&v);
        }
        if let Some(v) = prop("EnforceTrailingSlashConfigIgnoreUserAgents") {
            m.enforce_trailing_slash_config_ignore_user_agents = strings(&v);
        }
        if let Some(v) = prop("ForceWWW") {
            m.force_www = !v.is_empty();
        }
        if let Some(v) = prop("ForceSSL") {
            m.force_ssl = !v.is_empty();
        }
        if let Some(v) = prop("ForceBasicAuthToSSL") {
            m.force_basic_auth_to_ssl = (!v.is_null()).then(|| !v.is_empty());
        }
        if let Some(v) = prop("RedirectType") {
            m.redirect_type = v.to_php_string().parse().unwrap_or(301);
        }
        if let Some(v) = prop("EnabledEnvs") {
            m.enabled_envs = match v {
                ConfigValue::Bool(b) => EnabledEnvs::Bool(b),
                v => EnabledEnvs::List(strings(&v)),
            };
        }
        if let Some(v) = prop("ForceSSLPatterns") {
            m.force_ssl_patterns = strings(&v);
        }
        if let Some(v) = prop("ForceSSLDomain") {
            m.force_ssl_domain = (!v.is_null()).then(|| v.to_php_string());
        }
        m
    }

    /// `setEnforceTrailingSlashConfig()`.
    pub fn set_enforce_trailing_slash_config(&mut self, value: bool) -> &mut Self {
        self.enforce_trailing_slash_config = value;
        self
    }

    /// `getEnforceTrailingSlashConfig()`.
    pub fn get_enforce_trailing_slash_config(&self) -> bool {
        self.enforce_trailing_slash_config
    }

    /// `setEnforceTrailingSlashConfigIgnorePaths()`.
    pub fn set_enforce_trailing_slash_config_ignore_paths(&mut self, value: Vec<String>) -> &mut Self {
        self.enforce_trailing_slash_config_ignore_paths = value;
        self
    }

    /// `getEnforceTrailingSlashConfigIgnorePaths()`.
    pub fn get_enforce_trailing_slash_config_ignore_paths(&self) -> &[String] {
        &self.enforce_trailing_slash_config_ignore_paths
    }

    /// `setEnforceTrailingSlashConfigIgnoreUserAgents()`.
    pub fn set_enforce_trailing_slash_config_ignore_user_agents(&mut self, value: Vec<String>) -> &mut Self {
        self.enforce_trailing_slash_config_ignore_user_agents = value;
        self
    }

    /// `getEnforceTrailingSlashConfigIgnoreUserAgents()`.
    pub fn get_enforce_trailing_slash_config_ignore_user_agents(&self) -> &[String] {
        &self.enforce_trailing_slash_config_ignore_user_agents
    }

    /// `getForceSSLPatterns()`.
    pub fn get_force_ssl_patterns(&self) -> &[String] {
        &self.force_ssl_patterns
    }

    /// `setForceSSLPatterns()`.
    pub fn set_force_ssl_patterns(&mut self, patterns: Vec<String>) -> &mut Self {
        self.force_ssl_patterns = patterns;
        self
    }

    /// `getForceSSLDomain()`.
    pub fn get_force_ssl_domain(&self) -> Option<&str> {
        self.force_ssl_domain.as_deref()
    }

    /// `setForceSSLDomain()`.
    pub fn set_force_ssl_domain(&mut self, domain: Option<&str>) -> &mut Self {
        self.force_ssl_domain = domain.map(str::to_string);
        self
    }

    /// `getForceWWW()`.
    pub fn get_force_www(&self) -> bool {
        self.force_www
    }

    /// `setForceWWW()`.
    pub fn set_force_www(&mut self, force_www: bool) -> &mut Self {
        self.force_www = force_www;
        self
    }

    /// `getForceSSL()`.
    pub fn get_force_ssl(&self) -> bool {
        self.force_ssl
    }

    /// `setForceSSL()`.
    pub fn set_force_ssl(&mut self, force_ssl: bool) -> &mut Self {
        self.force_ssl = force_ssl;
        self
    }

    /// `setForceBasicAuthToSSL()`: None falls back to ForceSSL.
    pub fn set_force_basic_auth_to_ssl(&mut self, force: Option<bool>) -> &mut Self {
        self.force_basic_auth_to_ssl = force;
        self
    }

    /// getForceBasicAuthToSSL(): explicitly set, else on with ForceSSL
    pub fn get_force_basic_auth_to_ssl(&self) -> bool {
        self.force_basic_auth_to_ssl.unwrap_or_else(|| self.get_force_ssl())
    }

    /// `getRedirectType()`.
    pub fn get_redirect_type(&self) -> u16 {
        self.redirect_type
    }

    /// `setRedirectType()`.
    pub fn set_redirect_type(&mut self, redirect_type: u16) -> &mut Self {
        self.redirect_type = redirect_type;
        self
    }

    /// `getEnabledEnvs()`.
    pub fn get_enabled_envs(&self) -> &EnabledEnvs {
        &self.enabled_envs
    }

    /// `setEnabledEnvs()`.
    pub fn set_enabled_envs(&mut self, enabled_envs: EnabledEnvs) -> &mut Self {
        self.enabled_envs = enabled_envs;
        self
    }

    /// strtok(Environment::getEnv('REQUEST_URI'), '?')
    fn request_uri_path(&self) -> String {
        let uri = match &self.request_uri {
            Some(u) => u.clone(),
            None => Environment::get_env("REQUEST_URI").map(|v| v.to_php_string()).unwrap_or_default(),
        };
        // strtok() skips leading delimiters
        uri.trim_start_matches('?').split('?').next().unwrap_or("").to_string()
    }

    /// getRedirect($request)
    pub fn get_redirect(&self, request: &HTTPRequest) -> Option<HTTPResponse> {
        if !self.is_enabled() {
            return None;
        }
        let mut host = request.get_host().unwrap_or("").to_string();
        let mut scheme = request.get_scheme().to_string();
        let mut url = self.request_uri_path();
        if self.requires_ssl(request) {
            scheme = "https".into();
            // promote ssl domain if configured
            if let Some(d) = self.get_force_ssl_domain().filter(|d| !d.is_empty() && *d != "0") {
                host = d.to_string();
            }
        }
        if self.get_force_www() && !host.starts_with("www.") {
            host = format!("www.{host}");
        }
        if self.requires_trailing_slash_redirect(request, &url) {
            url = Controller::normalise_trailing_slash(&url);
        }
        if request.get_scheme() == scheme && request.get_host().unwrap_or("") == host && self.request_uri_path() == url {
            return None;
        }
        Some(self.redirect_to_scheme(request, &scheme, Some(&host)))
    }

    /// throwRedirectIfNeeded($request): the redirect as an HTTPResponse_Exception
    pub fn throw_redirect_if_needed(&self, request: Option<&HTTPRequest>) -> Result<(), HTTPResponseException> {
        let Some(request) = Self::get_or_validate_request(request) else { return Ok(()) };
        match self.get_redirect(&request) {
            Some(response) => Err(HTTPResponseException::new(ExceptionBody::Response(response), None, None).expect("a redirect response")),
            None => Ok(()),
        }
    }

    /// getOrValidateRequest($request): the given request or the Injector's HTTPRequest service
    fn get_or_validate_request(request: Option<&HTTPRequest>) -> Option<HTTPRequest> {
        match request {
            Some(r) => Some(r.clone()),
            None => Director::registered_request(),
        }
    }

    /// requiresSSL($request)
    fn requires_ssl(&self, request: &HTTPRequest) -> bool {
        if !self.get_force_ssl() {
            return false;
        }
        if request.get_scheme() == "https" {
            return false;
        }
        let patterns = self.get_force_ssl_patterns();
        if patterns.is_empty() {
            return true;
        }
        let relative_url = request.get_url(true);
        patterns.iter().any(|p| preg_match(p, &relative_url))
    }

    /// requiresTrailingSlashRedirect($request, $url)
    fn requires_trailing_slash_redirect(&self, request: &HTTPRequest, url: &str) -> bool {
        let url = url.split('#').next().unwrap_or("");
        let url = url.split('?').next().unwrap_or("");
        if !self.get_enforce_trailing_slash_config() {
            return false;
        }
        let request_path = request.get_url(false);
        if request_path == "/" || request_path.is_empty() {
            return false;
        }
        // Director::is_ajax()
        if request.is_ajax() {
            return false;
        }
        if request.get_extension().is_some_and(|e| !e.is_empty() && e != "0") {
            return false;
        }
        for path in self.get_enforce_trailing_slash_config_ignore_paths() {
            if Self::trailing_slash_for_comparison(&request_path).starts_with(&Self::trailing_slash_for_comparison(path)) {
                return false;
            }
        }
        let agents = self.get_enforce_trailing_slash_config_ignore_user_agents();
        if !agents.is_empty() {
            if let Some(ua) = request.get_header("User-Agent") {
                if agents.iter().any(|a| a == ua) {
                    return false;
                }
            }
        }
        let add_trailing_slash = Config::for_class(crate::control::controller::CLASS).uninherited("add_trailing_slash").is_some_and(|v| !v.is_empty());
        let has_trailing_slash = url.ends_with('/');
        !(add_trailing_slash == has_trailing_slash)
    }

    /// trailingSlashForComparison($path)
    fn trailing_slash_for_comparison(path: &str) -> String {
        format!("{}/", path.trim_matches('/'))
    }

    /// isEnabled()
    fn is_enabled(&self) -> bool {
        if !self.get_force_www() && !self.get_force_ssl() && !self.get_enforce_trailing_slash_config() {
            return false;
        }
        match self.get_enabled_envs() {
            EnabledEnvs::Bool(b) => *b,
            EnabledEnvs::List(envs) => {
                if Director::is_cli() && !envs.iter().any(|e| e == "cli") {
                    return false;
                }
                envs.is_empty() || envs.contains(&Director::get_environment_type())
            }
        }
    }

    /// hasBasicAuthPrompt($response)
    fn has_basic_auth_prompt(response: &HTTPResponse) -> bool {
        response.get_status_code() == 401 && response.get_header("WWW-Authenticate").is_some_and(|h| !h.is_empty())
    }

    /// redirectToScheme($request, $scheme, $host = null)
    fn redirect_to_scheme(&self, request: &HTTPRequest, scheme: &str, host: Option<&str>) -> HTTPResponse {
        let host = host.filter(|h| !h.is_empty()).or(request.get_host()).unwrap_or("");
        let url = Controller::join_links(&[&format!("{scheme}://{host}"), &Director::base_url(), &request.get_url(true)]);
        let mut response = HTTPResponse::create("");
        response.redirect(&url, self.get_redirect_type());
        response
    }

    /// The part of process() after `$delegate`: a basic auth prompt over http goes to https
    pub fn process_response(&self, request: &HTTPRequest, response: HTTPResponse) -> HTTPResponse {
        if Self::has_basic_auth_prompt(&response) && request.get_scheme() != "https" && self.get_force_basic_auth_to_ssl() {
            return self.redirect_to_scheme(request, "https", None);
        }
        response
    }
}

impl HTTPMiddleware for CanonicalURLMiddleware {
    fn process(&mut self, request: &mut HTTPRequest, delegate: &mut Delegate) -> HTTPResponse {
        if let Some(redirect) = self.get_redirect(request) {
            return redirect;
        }
        let response = delegate(request);
        self.process_response(request, response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(url: &str, host: &str) -> HTTPRequest {
        let mut r = HTTPRequest::new("GET", url, crate::php_serialize::PhpValue::arr(), crate::php_serialize::PhpValue::arr(), None);
        r.add_header("Host", host);
        r.set_scheme("http");
        r
    }

    #[test]
    fn redirects() {
        let mut m = CanonicalURLMiddleware::default();
        m.request_uri = Some("/about-us/?a=b".into());
        let r = req("about-us/", "example.com");
        let res = m.get_redirect(&r).expect("trailing slash");
        assert_eq!(res.get_status_code(), 301);
        assert_eq!(res.get_header("location"), Some("http://example.com/about-us"));
        // ignored path
        m.request_uri = Some("/admin/pages/".into());
        assert!(m.get_redirect(&req("admin/pages/", "example.com")).is_none());
        // canonical already
        m.request_uri = Some("/about-us".into());
        assert!(m.get_redirect(&req("about-us", "example.com")).is_none());
        m.set_force_ssl(true).set_force_www(true);
        let res = m.get_redirect(&req("about-us", "example.com")).unwrap();
        assert_eq!(res.get_header("location"), Some("https://www.example.com/about-us"));
        m.set_force_ssl_patterns(vec!["#^admin#i".into()]);
        let res = m.get_redirect(&req("about-us", "example.com")).unwrap();
        assert_eq!(res.get_header("location"), Some("http://www.example.com/about-us"));
        assert!(m.get_force_basic_auth_to_ssl());
        let mut r = req("about-us", "example.com");
        r.set_scheme("http");
        m.request_uri = None;
        crate::core::environment::Environment::set_env("REQUEST_URI", crate::php_serialize::PhpValue::str("/about-us"));
        let err = crate::control::director::Director::force_www(Some(&r)).unwrap_err();
        assert_eq!(err.get_response().get_header("location"), Some("http://www.example.com/about-us"));
        m.set_enabled_envs(EnabledEnvs::Bool(false));
        assert!(m.get_redirect(&req("about-us", "example.com")).is_none());
    }
}
