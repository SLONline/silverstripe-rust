//! `Symfony\Component\Cache\Adapter\AbstractAdapter` with `Traits\AbstractAdapterTrait`: ids from the
//! namespace (and its version, when versioning is on), deferred items committed by lifetime, and the
//! retries of failed bulk saves and deletes. The storage is a `Backend` (doFetch/doHave/doClear/
//! doDelete/doSave of the concrete adapter); an `Err` is an \Exception it throws.

use base64_lite::encode as base64_encode;

use crate::cache_item::{microtime, CacheItem};
use crate::marshaller::default_marshaller::CacheValue;

/// what doSave() returns: a bool, or the ids that failed
#[derive(Clone, Debug, PartialEq)]
pub enum SaveResult {
    /// `true` / `false` for the whole batch.
    Bool(bool),
    /// The ids that could not be saved.
    Failed(Vec<String>),
}

impl SaveResult {
    /// `true === $e || [] === $e`
    fn is_ok(&self) -> bool {
        matches!(self, SaveResult::Bool(true)) || matches!(self, SaveResult::Failed(f) if f.is_empty())
    }
}

/// the abstract methods of AbstractAdapterTrait
pub trait Backend {
    /// The PHP value type the backend stores.
    type Value: CacheValue;
    /// doFetch($ids): the values found
    fn do_fetch(&mut self, ids: &[String]) -> Result<Vec<(String, Self::Value)>, String>;
    /// doHave($id)
    fn do_have(&mut self, id: &str) -> Result<bool, String>;
    /// doClear($namespace)
    fn do_clear(&mut self, namespace: &str) -> Result<bool, String>;
    /// doDelete($ids)
    fn do_delete(&mut self, ids: &[String]) -> Result<bool, String>;
    /// doSave($values, $lifetime)
    fn do_save(&mut self, values: &[(String, Self::Value)], lifetime: i64) -> Result<SaveResult, String>;
}

/// AbstractAdapter::NS_SEPARATOR
pub const NS_SEPARATOR: &str = ":";

/// hash('xxh128', $data, true)
pub fn xxh128(data: &[u8]) -> [u8; 16] {
    twox_hash::XxHash3_128::oneshot(data).to_be_bytes()
}

/// `AbstractAdapter`: a PSR-6 pool over a storage backend.
pub struct AbstractAdapter<B: Backend> {
    /// The storage of the concrete adapter.
    pub backend: B,
    root_namespace: String,
    namespace: String,
    default_lifetime: i64,
    namespace_version: String,
    versioning_is_enabled: bool,
    deferred: Vec<(String, CacheItem<B::Value>)>,
    ids: Vec<(String, String)>,
    /// The maximum length to enforce for identifiers or null when no limit applies.
    pub max_id_length: Option<usize>,
}

impl<B: Backend> AbstractAdapter<B> {
    /// __construct($namespace, $defaultLifetime) of an adapter whose ids are at most `max_id_length` long
    pub fn new(backend: B, namespace: &str, default_lifetime: i64, max_id_length: Option<usize>) -> Result<Self, String> {
        let mut ns = String::new();
        if !namespace.is_empty() {
            if namespace.contains(NS_SEPARATOR) {
                if namespace.contains("::") {
                    return Err(format!("Cache namespace \"{namespace}\" contains empty sub-namespace."));
                }
                CacheItem::<B::Value>::validate_key(&namespace.replace(NS_SEPARATOR, ""))?;
            } else {
                CacheItem::<B::Value>::validate_key(namespace)?;
            }
            ns = format!("{namespace}{NS_SEPARATOR}");
        }
        if let Some(max) = max_id_length {
            if namespace.len() + 24 > max {
                return Err(format!("Namespace must be {} chars max, {} given (\"{namespace}\").", max as i64 - 24, namespace.len()));
            }
        }
        Ok(AbstractAdapter {
            backend,
            root_namespace: ns.clone(),
            namespace: ns,
            default_lifetime,
            namespace_version: String::new(),
            versioning_is_enabled: false,
            deferred: vec![],
            ids: vec![],
            max_id_length,
        })
    }

    fn deferred_has(&self, key: &str) -> bool {
        self.deferred.iter().any(|(k, _)| k == key)
    }

    /// createCacheItem($key, $value, $isHit)
    fn create_cache_item(key: &str, value: Option<B::Value>, is_hit: bool) -> CacheItem<B::Value> {
        let (value, metadata) = match value.map(CacheValue::unpack) {
            Some((v, m)) => (Some(v), m),
            None => (None, Default::default()),
        };
        CacheItem { key: key.to_string(), value, is_hit, expiry: None, metadata, is_taggable: false }
    }

    /// hasItem($key)
    pub fn has_item(&mut self, key: &str) -> Result<bool, String> {
        let id = self.get_id(key)?;
        if self.deferred_has(key) {
            self.commit()?;
        }
        Ok(self.backend.do_have(&id).unwrap_or(false))
    }

    /// clear($prefix)
    pub fn clear(&mut self, prefix: &str) -> bool {
        self.deferred.clear();
        let namespace_to_clear;
        let mut cleared = self.versioning_is_enabled;
        if cleared {
            let root_namespace = self.root_namespace.clone();
            let mut namespace_version_to_clear = self.namespace_version.clone();
            if namespace_version_to_clear.is_empty() {
                if let Ok(found) = self.backend.do_fetch(&[format!("{NS_SEPARATOR}{root_namespace}")]) {
                    for (_, v) in found {
                        namespace_version_to_clear = v.to_php_string();
                    }
                }
            }
            namespace_to_clear = format!("{root_namespace}{namespace_version_to_clear}");
            let namespace_version = Self::format_namespace_version(mt_rand());
            let e = self.backend.do_save(&[(format!("{NS_SEPARATOR}{root_namespace}"), B::Value::from_php_string(&namespace_version))], 0);
            if !matches!(&e, Ok(r) if r.is_ok()) {
                cleared = false;
            } else {
                self.namespace_version = namespace_version;
                self.ids.clear();
            }
        } else if prefix.contains(|c: char| !(c.is_ascii_alphanumeric() || "-+.:_".contains(c))) {
            return false;
        } else {
            namespace_to_clear = format!("{}{prefix}", self.namespace);
        }
        match self.backend.do_clear(&namespace_to_clear) {
            Ok(r) => r || cleared,
            Err(_) => false,
        }
    }

    /// deleteItem($key)
    pub fn delete_item(&mut self, key: &str) -> Result<bool, String> {
        self.delete_items(&[key.to_string()])
    }

    /// deleteItems($keys)
    pub fn delete_items(&mut self, keys: &[String]) -> Result<bool, String> {
        let mut ids: Vec<(String, String)> = vec![];
        for key in keys {
            let id = self.get_id(key)?;
            match ids.iter_mut().find(|(k, _)| k == key) {
                Some(e) => e.1 = id,
                None => ids.push((key.clone(), id)),
            }
            self.deferred.retain(|(k, _)| k != key);
        }
        let all: Vec<String> = ids.iter().map(|(_, id)| id.clone()).collect();
        if let Ok(true) = self.backend.do_delete(&all) {
            return Ok(true);
        }
        let mut ok = true;
        // When bulk-delete failed, retry each item individually
        for (_, id) in &ids {
            if let Ok(true) = self.backend.do_delete(std::slice::from_ref(id)) {
                continue;
            }
            ok = false;
        }
        Ok(ok)
    }

    /// getItem($key)
    pub fn get_item(&mut self, key: &str) -> Result<CacheItem<B::Value>, String> {
        let id = self.get_id(key)?;
        if self.deferred_has(key) {
            self.commit()?;
        }
        match self.backend.do_fetch(std::slice::from_ref(&id)) {
            Ok(found) => {
                let mut is_hit = false;
                let mut value = None;
                for (_, v) in found {
                    value = Some(v);
                    is_hit = true;
                }
                Ok(Self::create_cache_item(key, value, is_hit))
            }
            Err(_) => Ok(Self::create_cache_item(key, None, false)),
        }
    }

    /// getItems($keys): the items found first (in the order the backend returns them), then the misses
    pub fn get_items(&mut self, keys: &[String]) -> Result<Vec<(String, CacheItem<B::Value>)>, String> {
        let mut ids = vec![];
        let mut commit = false;
        for key in keys {
            ids.push(self.get_id(key)?);
            commit = commit || self.deferred_has(key);
        }
        if commit {
            self.commit()?;
        }
        let items = self.backend.do_fetch(&ids).unwrap_or_default();
        // array_combine($ids, $keys): a later duplicate id wins
        let mut map: Vec<(String, String)> = vec![];
        for (id, key) in ids.into_iter().zip(keys) {
            match map.iter_mut().find(|(i, _)| *i == id) {
                Some(e) => e.1 = key.clone(),
                None => map.push((id, key.clone())),
            }
        }
        Ok(Self::generate_items(items, map))
    }

    /// generateItems($items, &$keys)
    fn generate_items(items: Vec<(String, B::Value)>, mut keys: Vec<(String, String)>) -> Vec<(String, CacheItem<B::Value>)> {
        let mut out = vec![];
        for (id, value) in items {
            let Some(pos) = keys.iter().position(|(i, _)| *i == id) else {
                // Could not match value id to keys: the rest are misses
                break;
            };
            let (_, key) = keys.remove(pos);
            out.push((key.clone(), Self::create_cache_item(&key, Some(value), true)));
        }
        for (_, key) in keys {
            out.push((key.clone(), Self::create_cache_item(&key, None, false)));
        }
        out
    }

    /// save($item)
    pub fn save(&mut self, item: CacheItem<B::Value>) -> Result<bool, String> {
        self.save_deferred(item);
        self.commit()
    }

    /// saveDeferred($item)
    pub fn save_deferred(&mut self, item: CacheItem<B::Value>) -> bool {
        let key = item.key.clone();
        match self.deferred.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = item,
            None => self.deferred.push((key, item)),
        }
        true
    }

    /// enableVersioning($enable): the previous state
    pub fn enable_versioning(&mut self, enable: bool) -> bool {
        let was_enabled = self.versioning_is_enabled;
        self.versioning_is_enabled = enable;
        self.namespace_version.clear();
        self.ids.clear();
        was_enabled
    }

    /// reset()
    pub fn reset(&mut self) {
        if !self.deferred.is_empty() {
            let _ = self.commit();
        }
        self.namespace_version.clear();
        self.ids.clear();
    }

    /// getId($key): Err is the InvalidArgumentException of an invalid key
    pub fn get_id(&mut self, key: &str) -> Result<String, String> {
        let mut namespace = self.namespace.clone();

        if !self.namespace_version.is_empty() {
            namespace.push_str(&self.namespace_version);
        } else if self.versioning_is_enabled {
            let root_namespace = self.root_namespace.clone();
            self.ids.clear();
            self.namespace_version = format!("1{NS_SEPARATOR}");
            let version_id = format!("{NS_SEPARATOR}{root_namespace}");
            if let Ok(found) = self.backend.do_fetch(std::slice::from_ref(&version_id)) {
                for (_, v) in found {
                    self.namespace_version = v.to_php_string();
                }
                if self.namespace_version == format!("1{NS_SEPARATOR}") {
                    self.namespace_version = Self::format_namespace_version(now());
                    let _ = self.backend.do_save(&[(version_id, B::Value::from_php_string(&self.namespace_version))], 0);
                }
            }
            namespace.push_str(&self.namespace_version);
        }

        let mut id;
        if let Some((_, cached)) = self.ids.iter().find(|(k, _)| k == key) {
            id = cached.clone();
        } else {
            CacheItem::<B::Value>::validate_key(key)?;
            self.ids.push((key.to_string(), key.to_string()));
            if self.ids.len() > 1000 {
                // stop memory leak if there are many keys
                self.ids.drain(..500);
            }
            let Some(max) = self.max_id_length else {
                return Ok(format!("{namespace}{key}"));
            };
            id = format!("{namespace}{key}");
            if id.len() <= max {
                return Ok(id);
            }
            // Use xxh128 to favor speed over security, which is not an issue here
            let b64 = base64_encode(&xxh128(key.as_bytes()));
            let cut = b64.len() as isize - (self.namespace_version.len() as isize + 2);
            id = format!("{}{NS_SEPARATOR}", &b64[..cut.max(0) as usize]);
            if let Some(e) = self.ids.iter_mut().find(|(k, _)| k == key) {
                e.1 = id.clone();
            }
        }
        id = format!("{namespace}{id}");

        if self.max_id_length.is_some_and(|max| id.len() > max) {
            return Ok(base64_encode(&xxh128(id.as_bytes())));
        }
        Ok(id)
    }

    /// formatNamespaceVersion($value)
    fn format_namespace_version(value: u32) -> String {
        let b = base64_encode(&value.to_le_bytes());
        format!("{}{NS_SEPARATOR}", &b[..5]).replace('/', "_")
    }

    /// commit()
    pub fn commit(&mut self) -> Result<bool, String> {
        if self.deferred.is_empty() {
            return Ok(true);
        }
        let mut ok = true;
        let deferred = std::mem::take(&mut self.deferred);
        // mergeByLifetime
        let mut by_lifetime: Vec<(i64, Vec<(String, B::Value)>)> = vec![];
        let mut expired_ids = vec![];
        let now = microtime();
        for (key, item) in deferred {
            let ttl = match item.expiry {
                None => {
                    if 0 < self.default_lifetime {
                        self.default_lifetime
                    } else {
                        0
                    }
                }
                Some(e) if e == 0.0 => 0,
                Some(e) => {
                    let ttl = (0.1 + e - now) as i64;
                    if 0 >= ttl {
                        expired_ids.push(self.get_id(&key)?);
                        continue;
                    }
                    ttl
                }
            };
            let id = self.get_id(&key)?;
            let value = item.pack().unwrap_or_else(B::Value::null);
            match by_lifetime.iter_mut().find(|(l, _)| *l == ttl) {
                Some((_, values)) => match values.iter_mut().find(|(i, _)| *i == id) {
                    Some(e) => e.1 = value,
                    None => values.push((id, value)),
                },
                None => by_lifetime.push((ttl, vec![(id, value)])),
            }
        }
        let mut retry: Vec<(i64, Vec<String>)> = vec![];

        if !expired_ids.is_empty() && self.backend.do_delete(&expired_ids).is_err() {
            ok = false;
        }
        for (lifetime, values) in &by_lifetime {
            let e = self.backend.do_save(values, *lifetime);
            if matches!(&e, Ok(r) if r.is_ok()) {
                continue;
            }
            match &e {
                Ok(SaveResult::Failed(_)) => ok = false,
                _ if values.len() == 1 => ok = false,
                _ => retry.push((*lifetime, values.iter().map(|(id, _)| id.clone()).collect())),
            }
        }

        // When bulk-save failed, retry each item individually
        for (lifetime, ids) in retry {
            let values = &by_lifetime.iter().find(|(l, _)| *l == lifetime).unwrap().1;
            for id in ids {
                let v = values.iter().find(|(i, _)| *i == id).unwrap().1.clone();
                let e = self.backend.do_save(&[(id, v)], lifetime);
                if matches!(&e, Ok(r) if r.is_ok()) {
                    continue;
                }
                ok = false;
            }
        }

        Ok(ok)
    }
}

impl<B: Backend> Drop for AbstractAdapter<B> {
    /// __destruct()
    fn drop(&mut self) {
        if !self.deferred.is_empty() {
            let _ = self.commit();
        }
    }
}

fn now() -> u32 {
    microtime() as u32
}

/// mt_rand(): a random non-negative 31-bit int
fn mt_rand() -> u32 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    (h.finish() >> 33) as u32
}

mod base64_lite {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    /// base64_encode()
    pub fn encode(b: &[u8]) -> String {
        let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            out.push(T[(n >> 18) as usize & 63] as char);
            out.push(T[(n >> 12) as usize & 63] as char);
            out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
            out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_versions() {
        assert_eq!(base64_encode(&xxh128(b"abc")), "BrBatnM6YYV4r1+UiS85UA==");
        // php -r 'echo strtr(substr_replace(base64_encode(pack("V", 1733356800)), ":", 5), "/", "_");'
        assert_eq!(AbstractAdapter::<NoBackend>::format_namespace_version(1733356800), "AO1QZ:");
    }

    struct NoBackend;
    #[derive(Clone)]
    struct S(String);
    impl CacheValue for S {
        fn serialize(&self) -> Option<Vec<u8>> {
            Some(self.0.clone().into_bytes())
        }
        fn unserialize(b: &[u8]) -> Option<Self> {
            Some(S(String::from_utf8_lossy(b).into()))
        }
        fn null() -> Self {
            S(String::new())
        }
        fn php_false() -> Self {
            S(String::new())
        }
        fn from_php_string(s: &str) -> Self {
            S(s.into())
        }
        fn to_php_string(&self) -> String {
            self.0.clone()
        }
    }
    impl Backend for NoBackend {
        type Value = S;
        fn do_fetch(&mut self, _: &[String]) -> Result<Vec<(String, S)>, String> {
            Ok(vec![])
        }
        fn do_have(&mut self, _: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn do_clear(&mut self, _: &str) -> Result<bool, String> {
            Ok(true)
        }
        fn do_delete(&mut self, _: &[String]) -> Result<bool, String> {
            Ok(true)
        }
        fn do_save(&mut self, _: &[(String, S)], _: i64) -> Result<SaveResult, String> {
            Ok(SaveResult::Bool(true))
        }
    }
}
