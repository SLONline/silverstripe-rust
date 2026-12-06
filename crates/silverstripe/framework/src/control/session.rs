//! SilverStripe\Control\Session – the request's session, shared with PHP: the `FileSessionHandler`
//! save handler, the `php` serialize_handler and the PHPSESSID cookie. The parts of PHP's session
//! module the class drives (session_start(), session_regenerate_id(), session_destroy() and the
//! write at the end of the request) are emulated here.

use std::path::PathBuf;

use super::session_handler::abstract_session_handler::GC_MAXLIFETIME;
use super::session_handler::cache_session_handler::{self, CacheSessionHandler};
use super::session_handler::database_session_handler::{self, DatabaseSessionHandler};
use super::session_handler::file_session_handler::{self, FileSessionHandler};
use super::session_handler::SessionHandlerInterface;
use super::request::HttpRequest;
use crate::core::config::config::Config;
use ::config::collections::config_collection_interface::Exclude;
use crate::php_serialize::{session_decode, session_encode, Key, PhpValue};

/// PHP class name of `Session` (config lookups).
pub const CLASS: &str = "SilverStripe\\Control\\Session";

/// session_name()
pub const SESSION_NAME: &str = "PHPSESSID";

/// session.save_path of the server (php.ini)
static SAVE_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// session.gc_probability / session.gc_divisor
const GC_PROBABILITY: u32 = 1;
const GC_DIVISOR: u32 = 1000;

/// What the session reads of a request: its cookie, the User-Agent header and the scheme (the server's
/// raw request or an HTTPRequest)
pub trait SessionRequest {
    /// `$_COOKIE[$name]`
    fn session_cookie(&self, name: &str) -> Option<String>;

    /// `$request->getHeader('User-Agent')`
    fn session_user_agent(&self) -> Option<String>;

    /// Director::is_https($request)
    fn session_is_https(&self) -> bool;
}

impl SessionRequest for HttpRequest {
    fn session_cookie(&self, name: &str) -> Option<String> {
        self.cookie(name)
    }

    fn session_user_agent(&self) -> Option<String> {
        self.header("user-agent").map(str::to_string)
    }

    fn session_is_https(&self) -> bool {
        let request = super::http_request_builder::HTTPRequestBuilder::create_from_environment(self);
        super::director::Director::is_https(Some(&request))
    }
}

impl SessionRequest for super::http_request::HTTPRequest {
    fn session_cookie(&self, name: &str) -> Option<String> {
        let headers: Vec<&str> = self.get_headers().iter().filter(|(k, _)| k == "cookie").map(|(_, v)| v.as_str()).collect();
        super::cookie_jar::CookieJar::cookies_from_header(&headers).into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    fn session_user_agent(&self) -> Option<String> {
        self.get_header("user-agent").map(str::to_string)
    }

    fn session_is_https(&self) -> bool {
        super::director::Director::is_https(Some(self))
    }
}

/// session_get_cookie_params() as buildCookieParams() sets them
#[derive(Clone, Debug, PartialEq)]
pub struct CookieParams {
    /// Cookie lifetime in seconds (0: until the browser closes).
    pub lifetime: i64,
    /// Cookie path.
    pub path: String,
    /// Cookie domain, if any.
    pub domain: Option<String>,
    /// Secure flag.
    pub secure: bool,
    /// HttpOnly flag.
    pub httponly: bool,
    /// SameSite value.
    pub samesite: String,
}

/// `SilverStripe\Control\Session`: the request's session data and PHP session emulation.
pub struct Session {
    /// session.save_path
    save_path: PathBuf,
    /// `$this->data`: null until the session is started or written to
    data: PhpValue,
    /// `$this->started`
    started: bool,
    /// `$this->changedData`
    changed_data: PhpValue,
    /// session_id() while the PHP session is active
    id: Option<String>,
    /// `$_SESSION` while the PHP session is active
    session_vars: Option<PhpValue>,
    /// what the save handler's read() returned (session.lazy_write compares the data with it)
    read_data: Vec<u8>,
    /// session_set_save_handler()
    handler: Option<Box<dyn SessionHandlerInterface>>,
    /// Director::is_https() of the request the session belongs to (Controller::curr()->getRequest())
    request_is_https: bool,
    /// Set-Cookie headers emitted by session_start(), session_regenerate_id() and destroy()
    pub cookies: Vec<String>,
}

fn key_string(k: &Key) -> String {
    match k {
        Key::Str(s) => s.clone(),
        Key::Int(i) => i.to_string(),
    }
}

/// isset($var): set and not null
fn isset(v: Option<&PhpValue>) -> bool {
    !matches!(v, None | Some(PhpValue::Null))
}

/// `$value ?: []` is falsy
fn is_falsy(v: &PhpValue) -> bool {
    match v {
        PhpValue::Null => true,
        PhpValue::Bool(b) => !b,
        PhpValue::Int(i) => *i == 0,
        PhpValue::Float(f) => *f == 0.0,
        PhpValue::Str(s) => s.is_empty() || s == "0",
        PhpValue::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// php_session_valid_key(): the characters PHP accepts in a session ID
fn valid_key(id: &str) -> bool {
    id.len() <= 256 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b',' || b == b'-')
}

/// random hex string of `bytes * 2` chars
pub fn random_hex(bytes: usize) -> String {
    use std::io::Read;
    let mut buf = vec![0u8; bytes];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// session_create_id(): session.sid_length 32, session.sid_bits_per_character 4
fn create_sid() -> String {
    random_hex(16)
}

/// `$name` split as explode('.', $name)
fn parts(name: &str) -> std::str::Split<'_, char> {
    name.split('.')
}

impl Session {
    /// getSaveHandler(): SS_SESSION_SAVE_HANDLER_CLASS or the `save_handler` config
    pub fn get_save_handler() -> Option<Box<dyn SessionHandlerInterface>> {
        let service_name = crate::core::environment::Environment::get_env("SS_SESSION_SAVE_HANDLER_CLASS")
            .map(|v| v.to_php_string())
            .filter(|s| !s.is_empty())
            .or_else(|| Config::for_class(CLASS).get_string("save_handler").filter(|s| !s.is_empty()))?;
        match service_name.trim_start_matches('\\') {
            file_session_handler::CLASS => Some(Box::new(FileSessionHandler::default())),
            cache_session_handler::CLASS => Some(Box::new(CacheSessionHandler::service())),
            database_session_handler::CLASS => Some(Box::new(DatabaseSessionHandler::default())),
            _ => None,
        }
    }

    /// ini_set('session.save_path') of the server, once at startup
    pub fn set_save_path(path: PathBuf) {
        let _ = SAVE_PATH.set(path);
    }

    /// ini_get('session.save_path')
    pub fn save_path() -> PathBuf {
        SAVE_PATH.get().cloned().unwrap_or_else(std::env::temp_dir)
    }

    /// userAgent($request)
    fn user_agent(request: &(impl SessionRequest + ?Sized)) -> Option<String> {
        request.session_user_agent()
    }

    /// __construct(null): a session that is not started
    pub fn new(save_path: PathBuf) -> Session {
        Self::with_data(save_path, PhpValue::Null)
    }

    /// __construct($data): an array of data is a started session
    pub fn with_data(save_path: PathBuf, data: PhpValue) -> Session {
        let started = !matches!(data, PhpValue::Null);
        Session {
            save_path,
            data,
            started,
            changed_data: PhpValue::Array(vec![]),
            id: None,
            session_vars: None,
            read_data: vec![],
            handler: None,
            request_is_https: false,
            cookies: vec![],
        }
    }

    /// init($request): start the session of the request's cookie; a different user agent restarts it
    pub fn init(&mut self, request: &(impl SessionRequest + ?Sized)) -> Result<(), String> {
        self.request_is_https = request.session_is_https();
        if !self.is_started() && self.request_contains_session_id(request) {
            self.start(request)?;
        }
        // Funny business detected!
        if Config::for_class(CLASS).get("strict_user_agent_check", Exclude::NONE).is_none_or(|v| !v.is_empty()) && isset(self.data.get("HTTP_USER_AGENT")) {
            let stored = self.data.get("HTTP_USER_AGENT").cloned();
            if stored != Self::user_agent(request).map(PhpValue::Str) {
                self.clear_all();
                self.restart(request)?;
            }
        }
        Ok(())
    }

    /// restart($request): destroy the session and start it again
    pub fn restart(&mut self, request: &(impl SessionRequest + ?Sized)) -> Result<(), String> {
        self.destroy(true, Some(request));
        self.start(request)
    }

    /// isStarted()
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// requestContainsSessionId(): `(bool) Cookie::get(session_name())`
    pub fn request_contains_session_id(&self, request: &(impl SessionRequest + ?Sized)) -> bool {
        request.session_cookie(SESSION_NAME).is_some_and(|c| !c.is_empty() && c != "0")
    }

    /// start($request): session_start() with the save handler, then the stored data merged with the
    /// in-memory data. Err is an exception or a PHP warning of session_start().
    pub fn start(&mut self, request: &(impl SessionRequest + ?Sized)) -> Result<(), String> {
        if self.is_started() {
            return Err("Session has already started".into());
        }
        self.request_is_https = request.session_is_https();
        let mut data = PhpValue::Array(vec![]);
        if self.id.is_none() {
            let cookie_params = self.build_cookie_params(request.session_is_https())?;
            // session_save_path() of the deprecated session_store_path
            if let Some(path) = Config::for_class(CLASS).get_string("session_store_path").filter(|p| !p.is_empty() && p != "0") {
                self.save_path = PathBuf::from(path);
            }
            self.handler = Self::get_save_handler();
            self.session_start(request, &cookie_params)?;
            // Session start emits a cookie, but only if there's no existing session. If there is a session timeout
            // tied to this request, make sure the session is held for the entire timeout by refreshing the cookie age.
            if cookie_params.lifetime != 0 && self.request_contains_session_id(request) {
                let id = self.id.clone().unwrap_or_default();
                self.push_cookie(Some(&id), &cookie_params);
            }
            if let Some(vars) = &self.session_vars {
                // Initialise data from session store if present
                data = vars.clone();
                // Merge in existing in-memory data, taking priority over session store data
                let mem = std::mem::replace(&mut self.data, PhpValue::Null);
                if let PhpValue::Array(a) = mem {
                    Self::recursively_apply(&a, &mut data);
                }
            }
        }
        self.data = data;
        self.started = true;
        Ok(())
    }

    /// Set-Cookie of the session cookie: setcookie() / the cookie session_start() sends
    fn push_cookie(&mut self, value: Option<&str>, params: &CookieParams) {
        let expires = if value.is_some() && params.lifetime > 0 { chrono::Utc::now().timestamp() + params.lifetime } else { 0 };
        let domain = params.domain.clone().unwrap_or_default();
        if let Some(c) = crate::php_ops::setcookie(SESSION_NAME, value, expires, &params.path, &domain, params.secure, params.httponly, &params.samesite) {
            self.cookies.push(c);
        }
    }

    /// session_start() (session.use_strict_mode off: an unknown but valid ID is adopted)
    fn session_start(&mut self, request: &(impl SessionRequest + ?Sized), cookie_params: &CookieParams) -> Result<(), String> {
        let save_path = self.save_path.to_string_lossy().to_string();
        let mut handler = self.handler.take();
        let result = (|| {
            if let Some(h) = handler.as_mut() {
                if !h.open(&save_path, SESSION_NAME) {
                    return Err("session_start(): Failed to initialize storage module: user".to_string());
                }
            }
            let cookie = request.session_cookie(SESSION_NAME).filter(|c| !c.is_empty());
            let id = match cookie {
                Some(id) if !valid_key(&id) => {
                    return Err("session_start(): Session ID is too long or contains illegal characters. Only the A-Z, a-z, 0-9, \"-\", and \",\" characters are allowed".into());
                }
                Some(id) => id,
                None => {
                    let id = create_sid();
                    self.push_cookie(Some(&id), cookie_params);
                    id
                }
            };
            let read = match handler.as_mut() {
                Some(h) => h.read(&id)?.ok_or_else(|| "session_start(): Failed to read session data: user".to_string())?,
                None => self.files_read(&id),
            };
            // session.gc_probability / session.gc_divisor
            if let Some(h) = handler.as_mut() {
                let roll = u32::from_str_radix(&random_hex(4), 16).unwrap_or(u32::MAX) % GC_DIVISOR;
                if roll < GC_PROBABILITY {
                    h.gc(GC_MAXLIFETIME);
                }
            }
            let vars = session_decode(&read).map(|pairs| PhpValue::Array(pairs.into_iter().map(|(k, v)| (Key::Str(k), v)).collect())).unwrap_or(PhpValue::Array(vec![]));
            self.id = Some(id);
            self.read_data = read;
            self.session_vars = Some(vars);
            Ok(())
        })();
        self.handler = handler;
        result
    }

    /// the `files` save handler of PHP (no save handler configured)
    fn files_read(&self, id: &str) -> Vec<u8> {
        std::fs::read(self.save_path.join(format!("sess_{id}"))).unwrap_or_default()
    }

    /// buildCookieParams($request)
    fn build_cookie_params(&self, is_https: bool) -> Result<CookieParams, String> {
        let config = Config::for_class(CLASS);
        let timeout = config.get_int("timeout").unwrap_or(0);
        let mut path = config.get_string("cookie_path").filter(|p| !p.is_empty() && p != "0").unwrap_or_default();
        let mut domain = config.get_string("cookie_domain").filter(|d| !d.is_empty() && d != "0");
        if path.is_empty() {
            path = super::director::Director::base_url();
        }
        // Director::baseURL can return absolute domain names - this extracts the relevant parts
        // for the session otherwise we can get broken session cookies
        if super::director::Director::is_absolute_url(&path) {
            let url_parts = crate::php_ops::parse_url(&path);
            let host = url_parts.as_ref().and_then(|p| p.host.clone());
            path = url_parts.and_then(|p| p.path).unwrap_or_default();
            if domain.is_none() {
                domain = host;
            }
        }
        let same_site = self.get_cookie_samesite();
        super::cookie::Cookie::validate_same_site(&same_site)?;
        let secure = self.is_cookie_secure(&same_site, is_https);
        Ok(CookieParams { lifetime: timeout, path, domain: domain.filter(|d| !d.is_empty()), secure, httponly: true, samesite: same_site })
    }

    /// isCookieSecure($sameSite, $isHttps)
    fn is_cookie_secure(&self, same_site: &str, is_https: bool) -> bool {
        if same_site == super::cookie::Cookie::SAMESITE_NONE {
            return true;
        }
        is_https && Config::for_class(CLASS).get("cookie_secure", Exclude::NONE).is_none_or(|v| !v.is_empty())
    }

    /// destroy($removeCookie = true, $request = null)
    pub fn destroy(&mut self, remove_cookie: bool, request: Option<&(impl SessionRequest + ?Sized)>) {
        if let Some(id) = self.id.take() {
            if remove_cookie {
                let is_https = request.map(|r| r.session_is_https()).unwrap_or(self.request_is_https);
                if let Ok(params) = self.build_cookie_params(is_https) {
                    // Cookie::force_expiry()
                    self.push_cookie(None, &params);
                }
            }
            // session_destroy()
            match self.handler.as_mut() {
                Some(h) => {
                    h.destroy(&id);
                    h.close();
                }
                None => {
                    let _ = std::fs::remove_file(self.save_path.join(format!("sess_{id}")));
                }
            }
        }
        // Clean up the superglobal - session_destroy does not do it.
        self.session_vars = None;
        self.read_data.clear();
        self.data = PhpValue::Null;
        self.started = false;
    }

    /// set($name, $val)
    pub fn set(&mut self, name: &str, val: PhpValue) -> &mut Self {
        let var = Self::nested_value_ref(name, &mut self.data);
        // Mark changed
        if *var != val {
            *var = val;
            self.mark_changed(name);
        }
        self
    }

    /// markChanged($name)
    fn mark_changed(&mut self, name: &str) {
        let mut diff_var = &mut self.changed_data;
        for name_part in parts(name) {
            if !isset(diff_var.get(name_part)) {
                diff_var.set(name_part, PhpValue::Array(vec![]));
            }
            diff_var = diff_var.get_mut(name_part).unwrap();
            // Already diffed
            if *diff_var == PhpValue::Bool(true) {
                return;
            }
        }
        // Mark changed
        *diff_var = PhpValue::Bool(true);
    }

    /// addToArray($name, $val)
    pub fn add_to_array(&mut self, name: &str, val: PhpValue) {
        let mut var = &mut self.data;
        let mut diff_var = &mut self.changed_data;
        for n in parts(name) {
            if var.get(n).is_none() {
                var.set(n, PhpValue::Null);
            }
            var = var.get_mut(n).unwrap();
            if diff_var.get(n).is_none() {
                diff_var.set(n, PhpValue::Null);
            }
            diff_var = diff_var.get_mut(n).unwrap();
        }
        // $var[] = $val
        let next = match &*var {
            PhpValue::Array(a) => a.iter().filter_map(|(k, _)| if let Key::Int(i) = k { Some(*i + 1) } else { None }).max().unwrap_or(0).max(0),
            _ => 0,
        };
        var.set(&next.to_string(), val.clone());
        let size = match &*var {
            PhpValue::Array(a) => a.len() as i64,
            _ => 1,
        };
        diff_var.set(&(size - 1).to_string(), val);
    }

    /// get($name)
    pub fn get(&self, name: &str) -> Option<&PhpValue> {
        Self::nested_value(name, &self.data)
    }

    /// get($name) of a string (or int) value
    pub fn get_str(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            PhpValue::Str(s) => Some(s.clone()),
            PhpValue::Int(i) => Some(i.to_string()),
            _ => None,
        }
    }

    /// get($name) of an int value
    pub fn get_int(&self, name: &str) -> Option<i64> {
        self.get(name).and_then(|v| v.as_int())
    }

    /// clear($name)
    pub fn clear(&mut self, name: &str) -> &mut Self {
        // Get var by path; unset var
        if self.get(name).is_some() {
            // Unset parent key
            let mut parent_parts: Vec<&str> = parts(name).collect();
            let base_part = parent_parts.pop().unwrap_or("");
            if !parent_parts.is_empty() {
                let parent = Self::nested_value_ref(&parent_parts.join("."), &mut self.data);
                parent.remove(base_part);
            } else {
                self.data.remove(name);
            }
            self.mark_changed(name);
        }
        self
    }

    /// clearAll()
    pub fn clear_all(&mut self) {
        if let PhpValue::Array(a) = &self.data {
            let keys: Vec<String> = a.iter().map(|(k, _)| key_string(k)).collect();
            for k in keys {
                self.clear(&k);
            }
        }
    }

    /// getAll()
    pub fn get_all(&self) -> &PhpValue {
        &self.data
    }

    /// `$session->getAll()` is a non-empty array
    pub fn has_data(&self) -> bool {
        matches!(&self.data, PhpValue::Array(a) if !a.is_empty())
    }

    /// finalize($request)
    pub fn finalize(&mut self, request: &(impl SessionRequest + ?Sized)) {
        let ua = Self::user_agent(request).map(PhpValue::Str).unwrap_or(PhpValue::Null);
        self.set("HTTP_USER_AGENT", ua);
    }

    /// save($request), then the write of the session at the end of the request (session_write_close()
    /// with session.lazy_write)
    pub fn save(&mut self, request: &(impl SessionRequest + ?Sized)) {
        if !is_falsy(&self.changed_data) {
            self.finalize(request);
            if !self.is_started() && self.start(request).is_err() {
                return;
            }
            // Apply all changes recursively, implicitly writing them to the actual PHP session store.
            if let Some(mut vars) = self.session_vars.take() {
                let changes = self.changed_data.clone();
                Self::recursively_apply_changes(&changes, Some(&self.data), &mut vars);
                self.session_vars = Some(vars);
            }
        }
        self.write_close();
    }

    /// session_write_close(): write `$_SESSION`, or only update the timestamp when it is unchanged
    fn write_close(&mut self) {
        let (Some(id), Some(vars)) = (&self.id, &self.session_vars) else { return };
        let pairs: Vec<(String, PhpValue)> = match vars {
            PhpValue::Array(a) => a.iter().map(|(k, v)| (key_string(k), v.clone())).collect(),
            _ => vec![],
        };
        let encoded = session_encode(&pairs);
        let id = id.clone();
        match self.handler.as_mut() {
            Some(h) => {
                if encoded == self.read_data {
                    h.update_timestamp(&id, &encoded);
                } else {
                    h.write(&id, &encoded);
                }
                h.close();
            }
            None => {
                let file = self.save_path.join(format!("sess_{id}"));
                if encoded == self.read_data {
                    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
                        let _ = f.set_modified(std::time::SystemTime::now());
                    }
                } else {
                    let _ = std::fs::write(&file, &encoded);
                }
            }
        }
        self.read_data = encoded;
    }

    /// recursivelyApply($data, &$dest)
    fn recursively_apply(data: &[(Key, PhpValue)], dest: &mut PhpValue) {
        for (k, v) in data {
            let key = key_string(k);
            match v {
                PhpValue::Array(inner) => {
                    if !matches!(dest.get(&key), Some(PhpValue::Array(_))) {
                        dest.set(&key, PhpValue::Array(vec![]));
                    }
                    Self::recursively_apply(inner, dest.get_mut(&key).unwrap());
                }
                v => dest.set(&key, v.clone()),
            }
        }
    }

    /// changedData()
    pub fn changed_data(&self) -> &PhpValue {
        &self.changed_data
    }

    /// &nestedValueRef($name, &$source)
    fn nested_value_ref<'a>(name: &str, source: &'a mut PhpValue) -> &'a mut PhpValue {
        let mut var = source;
        for name_part in parts(name) {
            if matches!(var, PhpValue::Null) {
                *var = PhpValue::Array(vec![]);
            }
            if !isset(var.get(name_part)) {
                var.set(name_part, PhpValue::Null);
            }
            var = var.get_mut(name_part).unwrap();
        }
        var
    }

    /// nestedValue($name, $source)
    fn nested_value<'a>(name: &str, source: &'a PhpValue) -> Option<&'a PhpValue> {
        let mut var = source;
        for name_part in parts(name) {
            let v = var.get(name_part);
            if !isset(v) {
                return None;
            }
            var = v.unwrap();
        }
        Some(var)
    }

    /// recursivelyApplyChanges($changes, $source, &$destination)
    fn recursively_apply_changes(changes: &PhpValue, source: Option<&PhpValue>, destination: &mut PhpValue) {
        let empty = PhpValue::Array(vec![]);
        let source = source.filter(|s| !is_falsy(s)).unwrap_or(&empty);
        // foreach over a non-array is a warning and does nothing
        let PhpValue::Array(changes) = changes else { return };
        for (key, changed) in changes {
            let key = key_string(key);
            if *changed == PhpValue::Bool(true) {
                // Determine if replacement or removal
                match source.get(&key) {
                    Some(v) => destination.set(&key, v.clone()),
                    None => {
                        destination.remove(&key);
                    }
                }
            } else {
                // Recursively apply
                let source_val = Self::nested_value(&key, source);
                let dest_val = Self::nested_value_ref(&key, destination);
                Self::recursively_apply_changes(changed, source_val, dest_val);
            }
        }
    }

    /// regenerateSessionId(): session_regenerate_id(true) of an active session
    pub fn regenerate_session_id(&mut self) {
        let Some(old) = self.id.take() else { return };
        if let Some(h) = self.handler.as_mut() {
            h.destroy(&old);
        } else {
            let _ = std::fs::remove_file(self.save_path.join(format!("sess_{old}")));
        }
        let id = create_sid();
        if let Ok(params) = self.build_cookie_params(self.request_is_https) {
            self.push_cookie(Some(&id), &params);
        }
        // the new ID's data is read; $_SESSION is written under it at the end of the request
        self.read_data = match self.handler.as_mut() {
            Some(h) => h.read(&id).ok().flatten().unwrap_or_default(),
            None => self.files_read(&id),
        };
        self.id = Some(id);
    }

    /// getCookieSamesite()
    fn get_cookie_samesite(&self) -> String {
        Config::for_class(CLASS)
            .get_string("cookie_samesite")
            .unwrap_or_else(|| super::cookie::Cookie::SAMESITE_STRICT.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Req {
        cookie: Option<String>,
        ua: Option<String>,
    }

    impl SessionRequest for Req {
        fn session_cookie(&self, _name: &str) -> Option<String> {
            self.cookie.clone()
        }
        fn session_user_agent(&self) -> Option<String> {
            self.ua.clone()
        }
        fn session_is_https(&self) -> bool {
            false
        }
    }

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("ss-sess-{}", random_hex(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn tracks_changes_like_php() {
        let mut s = Session::with_data(PathBuf::new(), PhpValue::Array(vec![]));
        assert!(s.is_started());
        s.set("a.b", PhpValue::Int(1));
        s.set("a.c", PhpValue::Int(2));
        s.set("x", PhpValue::Int(3));
        s.set("x", PhpValue::Int(3));
        assert_eq!(s.get_int("a.b"), Some(1));
        let mut expect = PhpValue::Array(vec![]);
        expect.set("a", PhpValue::Array(vec![]));
        expect.get_mut("a").unwrap().set("b", PhpValue::Bool(true));
        expect.get_mut("a").unwrap().set("c", PhpValue::Bool(true));
        expect.set("x", PhpValue::Bool(true));
        assert_eq!(s.changed_data(), &expect);
        s.clear("a.b");
        s.clear("missing");
        assert!(s.get("a.b").is_none());
        // an already diffed parent stays diffed
        s.set("x.y", PhpValue::Int(1));
        assert_eq!(s.changed_data().get("x"), Some(&PhpValue::Bool(true)));

        // applying the changes onto the store: replaced and removed keys
        let mut store = PhpValue::Array(vec![]);
        store.set("a", PhpValue::Array(vec![]));
        store.get_mut("a").unwrap().set("b", PhpValue::Int(9));
        store.set("keep", PhpValue::Int(5));
        let changes = s.changed_data().clone();
        Session::recursively_apply_changes(&changes, Some(&s.data), &mut store);
        assert_eq!(store.get("a").and_then(|a| a.get("b")), None);
        assert_eq!(store.get("a").and_then(|a| a.get("c")), Some(&PhpValue::Int(2)));
        assert_eq!(store.get("keep"), Some(&PhpValue::Int(5)));
    }

    #[test]
    fn add_to_array_records_the_value() {
        let mut s = Session::new(PathBuf::new());
        s.add_to_array("list", PhpValue::str("a"));
        s.add_to_array("list", PhpValue::str("b"));
        assert_eq!(s.get("list.1"), Some(&PhpValue::str("b")));
        assert_eq!(s.changed_data().get("list").and_then(|l| l.get("1")), Some(&PhpValue::str("b")));
        // PHP applies such a change as a null (foreach over the value does nothing)
        let mut store = PhpValue::Array(vec![]);
        let changes = s.changed_data().clone();
        Session::recursively_apply_changes(&changes, Some(&s.data), &mut store);
        assert_eq!(store.get("list").and_then(|l| l.get("1")), Some(&PhpValue::Null));
    }

    /// the same steps in PHP (Session([]), addToArray, set, clear, save onto a $_SESSION) give
    /// changedData {"list":["a","b"],"a":{"b":true,"c":true}} and
    /// $_SESSION {"a":{"c":2},"keep":5,"list":[null,null],"HTTP_USER_AGENT":"UA"}
    #[test]
    fn save_applies_changes_like_php() {
        let mut s = Session::with_data(PathBuf::new(), PhpValue::arr());
        s.add_to_array("list", PhpValue::str("a"));
        s.add_to_array("list", PhpValue::str("b"));
        s.set("a.b", PhpValue::Int(1));
        s.set("a.c", PhpValue::Int(2));
        s.clear("a.b");
        let list = s.changed_data().get("list").unwrap();
        assert_eq!((list.get("0"), list.get("1")), (Some(&PhpValue::str("a")), Some(&PhpValue::str("b"))));
        assert_eq!(s.changed_data().get("a").and_then(|a| a.get("b")), Some(&PhpValue::Bool(true)));
        let mut vars = PhpValue::arr();
        vars.set("a", PhpValue::arr());
        vars.get_mut("a").unwrap().set("b", PhpValue::Int(9));
        vars.set("keep", PhpValue::Int(5));
        s.session_vars = Some(vars);
        s.save(&Req { cookie: None, ua: Some("UA".into()) });
        let vars = s.session_vars.as_ref().unwrap();
        assert_eq!(vars.get("a").and_then(|a| a.get("b")), None);
        assert_eq!(vars.get("a").and_then(|a| a.get("c")), Some(&PhpValue::Int(2)));
        assert_eq!(vars.get("keep"), Some(&PhpValue::Int(5)));
        let list = vars.get("list").unwrap();
        assert_eq!((list.get("0"), list.get("1")), (Some(&PhpValue::Null), Some(&PhpValue::Null)));
        assert_eq!(vars.get("HTTP_USER_AGENT"), Some(&PhpValue::str("UA")));
    }

    #[test]
    fn starts_saves_and_restarts() {
        let dir = tmp();
        let mut s = Session::new(dir.clone());
        let anon = Req { cookie: None, ua: Some("UA".into()) };
        s.init(&anon).unwrap();
        assert!(!s.is_started());
        s.set("k", PhpValue::str("v"));
        s.save(&anon);
        assert_eq!(s.cookies.len(), 1);
        let id = s.id.clone().unwrap();
        assert!(s.cookies[0].starts_with(&format!("PHPSESSID={id}; path=/; HttpOnly; SameSite=Strict")));
        let file = dir.join(format!("sess_{id}"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "k|s:1:\"v\";HTTP_USER_AGENT|s:2:\"UA\";");

        // the next request reads it
        let back = Req { cookie: Some(id.clone()), ua: Some("UA".into()) };
        let mut s2 = Session::new(dir.clone());
        s2.init(&back).unwrap();
        assert_eq!(s2.get_str("k").as_deref(), Some("v"));
        assert!(s2.cookies.is_empty());

        // another user agent: the session is destroyed and started again under the cookie's ID
        let other = Req { cookie: Some(id.clone()), ua: Some("Other".into()) };
        let mut s3 = Session::new(dir.clone());
        s3.init(&other).unwrap();
        assert!(s3.is_started());
        assert!(s3.get("k").is_none());
        assert_eq!(s3.cookies, vec!["PHPSESSID=deleted; expires=Thu, 01 Jan 1970 00:00:01 GMT; Max-Age=0; path=/; HttpOnly; SameSite=Strict".to_string()]);
        assert_eq!(s3.id.as_deref(), Some(id.as_str()));

        // invalid IDs fail as in PHP
        let mut s4 = Session::new(dir.clone());
        assert!(s4.init(&Req { cookie: Some("abc".into()), ua: None }).is_err());
        let mut s5 = Session::new(dir.clone());
        assert!(s5.init(&Req { cookie: Some("a$b".into()), ua: None }).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
