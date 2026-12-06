//! SilverStripe\Security\Confirmation\Storage – confirmation items, the success / failure URLs and the
//! original request, kept in the session under `SilverStripe.Security.Confirmation.Storage.<id>`

use super::item::Item;
use crate::control::join_links;
use crate::control::session::Session;
use crate::php_hash::{base64_encode, bin2hex, random_bytes, sha512};
use crate::php_serialize::{php_bytes_to_string, php_string_to_bytes, Key, PhpValue};

/// `Confirmation\Storage`: confirmation items and URLs kept in the session under one storage id.
pub struct Storage<'a> {
    session: &'a mut Session,
    id: String,
}

impl<'a> Storage<'a> {
    /// Storage::__construct($session, $id, $new = true)
    pub fn new(session: &'a mut Session, id: &str, new: bool) -> Storage<'a> {
        let id = id.trim();
        assert!(!id.is_empty(), "Storage ID must not be empty");
        let mut s = Storage { session, id: id.to_string() };
        if new {
            s.cleanup();
        }
        s
    }

    /// Storage::cleanup(): expire the post data cookie and remove all the data
    pub fn cleanup(&mut self) {
        let key = self.get_cookie_key();
        let _ = crate::control::cookie::Cookie::force_expiry(&key, None, None, false, true, "");
        let ns = self.get_namespace(None);
        self.session.clear(&ns);
    }

    /// Storage::confirm(): every item's hash must be in the data with the value '1'
    pub fn confirm(&mut self, data: &PhpValue) -> bool {
        for mut item in self.get_items() {
            let key = base64_encode(&php_string_to_bytes(&self.get_token_hash(&item)));
            if data.get(&key).and_then(|v| v.as_str()) != Some("1") {
                return false;
            }
            item.confirm();
            self.put_item(&item);
        }
        true
    }

    /// Storage::getHashedItems(): base64 token hash => '1'
    pub fn get_hashed_items(&mut self) -> Vec<(String, String)> {
        self.get_items().iter().map(|item| (base64_encode(&php_string_to_bytes(&self.get_token_hash(item))), "1".to_string())).collect()
    }

    /// Storage::getTokenHash(): sha512(salt . token), raw (as a PHP byte string)
    pub fn get_token_hash(&mut self, item: &Item) -> String {
        let mut salted = php_string_to_bytes(&self.get_session_salt()).into_owned();
        salted.extend_from_slice(item.get_token().as_bytes());
        php_bytes_to_string(&sha512(&salted))
    }

    /// Storage::getCookieKey()
    pub fn get_cookie_key(&mut self) -> String {
        let mut b = php_string_to_bytes(&self.get_session_salt()).into_owned();
        b.extend_from_slice(b"cookie key");
        bin2hex(&sha512(&b))
    }

    /// Storage::getCsrfToken()
    pub fn get_csrf_token(&mut self) -> String {
        let mut b = php_string_to_bytes(&self.get_session_salt()).into_owned();
        b.extend_from_slice(b"csrf token");
        base64_encode(&sha512(&b))
    }

    /// Storage::getSessionSalt(): generated on first use
    pub fn get_session_salt(&mut self) -> String {
        let key = self.get_namespace(Some("salt"));
        if let Some(s) = self.session.get_str(&key).filter(|s| !s.is_empty()) {
            return s;
        }
        let salt = php_bytes_to_string(&random_bytes(64));
        self.session.set(&key, PhpValue::Str(salt.clone()));
        salt
    }

    /// Storage::putItem(): stored under its token hash
    pub fn put_item(&mut self, item: &Item) {
        let key = self.get_namespace(Some("items"));
        let token = self.get_token_hash(item);
        let mut items = match self.session.get(&key) {
            Some(v @ PhpValue::Array(_)) => v.clone(),
            _ => PhpValue::Array(vec![]),
        };
        if let PhpValue::Array(a) = &mut items {
            match a.iter_mut().find(|(k, _)| matches!(k, Key::Str(s) if *s == token)) {
                Some(e) => e.1 = item.to_php(),
                None => a.push((Key::Str(token), item.to_php())),
            }
        }
        self.session.set(&key, items);
    }

    /// Storage::getItems()
    pub fn get_items(&self) -> Vec<Item> {
        match self.session.get(&self.get_namespace(Some("items"))) {
            Some(PhpValue::Array(a)) => a.iter().filter_map(|(_, v)| Item::from_php(v)).collect(),
            _ => vec![],
        }
    }

    /// Storage::getItem()
    pub fn get_item(&self, key: &str) -> Option<Item> {
        self.get_items().into_iter().find(|i| i.get_token() == key)
    }

    /// Storage::setSuccessRequest(): the URL (with the query) and the method; POST data goes to a cookie
    /// with its checksum in the session
    pub fn set_success_request(&mut self, url_with_query: &str, http_method: &str, post_vars: &[(String, String)]) {
        let url = join_links(&["/", url_with_query]);
        self.set_success_url(&url);
        let key = self.get_namespace(Some("httpMethod"));
        self.session.set(&key, PhpValue::str(http_method));
        if http_method == "POST" {
            let checksum = self.set_success_post_vars(post_vars);
            let key = self.get_namespace(Some("postChecksum"));
            self.session.set(&key, PhpValue::Str(checksum));
        }
    }

    /// Storage::setSuccessPostVars(): the data as a JSON cookie, returns the raw sha512 checksum
    fn set_success_post_vars(&mut self, data: &[(String, String)]) -> String {
        let mut checksum = vec![];
        let mut cookie = PhpValue::Array(vec![]);
        for (i, (k, v)) in data.iter().enumerate() {
            checksum.extend_from_slice(k.as_bytes());
            checksum.extend_from_slice(v.as_bytes());
            if let PhpValue::Array(a) = &mut cookie {
                a.push((Key::Int(i as i64), PhpValue::Array(vec![(Key::Int(0), PhpValue::str(k.as_str())), (Key::Int(1), PhpValue::str(v.as_str()))])));
            }
        }
        let key = self.get_cookie_key();
        // Cookie::set($cookieKey, $cookieData, 0): a session cookie
        let _ = crate::control::cookie::Cookie::set(&key, Some(&cookie.json_encode()), 0.0, None, None, false, true, "");
        php_bytes_to_string(&sha512(&checksum))
    }

    /// Storage::getHttpMethod()
    pub fn get_http_method(&self) -> Option<String> {
        self.session.get_str(&self.get_namespace(Some("httpMethod")))
    }

    /// Storage::getSuccessPostVars(): the POST data of the cookie when its checksum matches
    pub fn get_success_post_vars(&mut self, cookie: Option<&str>) -> Option<Vec<(String, String)>> {
        let control = self.session.get_str(&self.get_namespace(Some("postChecksum"))).filter(|s| !s.is_empty())?;
        let data: serde_json::Value = serde_json::from_str(cookie.filter(|c| !c.is_empty())?).ok()?;
        let pairs = data.as_array()?;
        let mut checksum = vec![];
        let mut out = vec![];
        for pair in pairs {
            let k = pair.get(0)?.as_str()?.to_string();
            let v = pair.get(1)?.as_str()?.to_string();
            checksum.extend_from_slice(k.as_bytes());
            checksum.extend_from_slice(v.as_bytes());
            out.push((k, v));
        }
        (php_string_to_bytes(&control).as_ref() == sha512(&checksum).as_slice()).then_some(out)
    }

    /// `Storage::setSuccessUrl()`
    pub fn set_success_url(&mut self, url: &str) {
        let key = self.get_namespace(Some("successUrl"));
        self.session.set(&key, PhpValue::str(url));
    }

    /// `Storage::getSuccessUrl()`
    pub fn get_success_url(&self) -> Option<String> {
        self.session.get_str(&self.get_namespace(Some("successUrl")))
    }

    /// `Storage::setFailureUrl()`
    pub fn set_failure_url(&mut self, url: &str) {
        let key = self.get_namespace(Some("failureUrl"));
        self.session.set(&key, PhpValue::str(url));
    }

    /// `Storage::getFailureUrl()`
    pub fn get_failure_url(&self) -> Option<String> {
        self.session.get_str(&self.get_namespace(Some("failureUrl")))
    }

    /// Storage::check(): every item is stored and confirmed
    pub fn check(&self, items: &[Item]) -> bool {
        let stored = self.get_items();
        for to_confirm in items {
            // the first stored item with the token decides
            match stored.iter().find(|i| i.get_token() == to_confirm.get_token()) {
                Some(i) if i.is_confirmed() => continue,
                _ => return false,
            }
        }
        true
    }

    /// Storage::getNamespace()
    fn get_namespace(&self, key: Option<&str>) -> String {
        format!("SilverStripe.Security.Confirmation.Storage.{}{}", self.id, key.map(|k| format!(".{k}")).unwrap_or_default())
    }

    /// The session the storage writes to (Rust-only accessor).
    pub fn session(&mut self) -> &mut Session {
        self.session
    }
}
