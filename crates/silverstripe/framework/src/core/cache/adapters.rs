//! The cache pools DefaultCacheFactory builds (Symfony ArrayAdapter, FilesystemAdapter and ChainAdapter
//! behind a Psr16Cache).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};

use super::CacheInterface;
use crate::php_serialize::{unserialize, PhpValue};

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// the expiry of an item saved with `ttl` (None: the pool's default lifetime; 0 lifetime: never)
fn expiry(ttl: Option<i64>, default_lifetime: i64) -> Option<f64> {
    match ttl.unwrap_or(default_lifetime) {
        0 if ttl.is_none() => None,
        n => Some(now() + n as f64),
    }
}

/// Psr16Cache::set(): a zero or negative TTL deletes the item
fn expired_ttl(ttl: Option<i64>) -> bool {
    matches!(ttl, Some(n) if n <= 0)
}

/// Symfony ArrayAdapter: an in-memory pool (the values are kept serialized, as `storeSerialized` does)
pub struct ArrayCache {
    /// The lifetime (seconds) of items set without a TTL; 0 means no expiry.
    pub default_lifetime: i64,
    items: Mutex<HashMap<String, (String, Option<f64>)>>,
}

impl ArrayCache {
    /// An empty pool with the given default lifetime.
    pub fn new(default_lifetime: i64) -> ArrayCache {
        ArrayCache { default_lifetime, items: Mutex::new(HashMap::new()) }
    }
}

impl CacheInterface for ArrayCache {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        let mut items = self.items.lock().unwrap();
        match items.get(key) {
            Some((_, Some(exp))) if *exp <= now() => {
                items.remove(key);
                default
            }
            Some((v, _)) => unserialize(v).unwrap_or(default),
            None => default,
        }
    }
    fn has(&self, key: &str) -> bool {
        let items = self.items.lock().unwrap();
        matches!(items.get(key), Some((_, e)) if e.is_none_or(|e| e > now()))
    }
    fn delete(&self, key: &str) -> bool {
        self.items.lock().unwrap().remove(key);
        true
    }
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        if expired_ttl(ttl) {
            return self.delete(key);
        }
        self.items.lock().unwrap().insert(key.to_string(), (value.to_serialized(), expiry(ttl, self.default_lifetime)));
        true
    }
    fn clear(&self) -> bool {
        self.items.lock().unwrap().clear();
        true
    }
    fn reset(&self) {
        self.clear();
    }
}

/// Symfony FilesystemAdapter: one file per item under `<directory>/<namespace or @>/`, holding
/// `"<expiresAt>\n<rawurlencode(key)>\n<serialize(value)>"` (expiresAt 0: never)
///
/// The file name is a hash of the key; Symfony hashes with xxh128, here md5 (no cache is shared with PHP).
pub struct FilesystemCache {
    /// The pool's directory: `<directory>/<namespace or @>/`.
    pub directory: String,
    /// The lifetime (seconds) of items set without a TTL; 0 means no expiry.
    pub default_lifetime: i64,
}

impl FilesystemCache {
    /// FilesystemCommonTrait::init()
    pub fn new(namespace: &str, default_lifetime: i64, directory: &str) -> FilesystemCache {
        let ns = if namespace.is_empty() { "@" } else { namespace };
        let directory = format!("{}/{ns}/", directory.trim_end_matches('/'));
        let _ = std::fs::create_dir_all(&directory);
        FilesystemCache { directory, default_lifetime }
    }

    /// FilesystemCommonTrait::getFile(): `<dir>/<H>/<A>/<rest of the hash>`
    fn file(&self, key: &str) -> String {
        let digest = Md5::digest(key.as_bytes());
        let hash: String = crate::php_hash::base64_encode(&digest).replace('/', "-");
        let mut c = hash.chars();
        let (a, b) = (c.next().unwrap_or('_').to_ascii_uppercase(), c.next().unwrap_or('_').to_ascii_uppercase());
        format!("{}{a}/{b}/{}", self.directory, &hash[2..hash.len().min(22)])
    }

    /// the expiry and serialized value of a saved file, when it's still valid
    fn read(&self, file: &str) -> Option<String> {
        let data = std::fs::read_to_string(file).ok()?;
        let mut parts = data.splitn(3, '\n');
        let expires: f64 = parts.next()?.parse().ok()?;
        let _key = parts.next()?;
        if expires != 0.0 && expires <= now() {
            let _ = std::fs::remove_file(file);
            return None;
        }
        parts.next().map(str::to_string)
    }

    fn files(&self) -> Vec<std::path::PathBuf> {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
        let mut out = vec![];
        walk(std::path::Path::new(&self.directory), &mut out);
        out
    }
}

impl CacheInterface for FilesystemCache {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        self.read(&self.file(key)).and_then(|v| unserialize(&v)).unwrap_or(default)
    }
    fn has(&self, key: &str) -> bool {
        self.read(&self.file(key)).is_some()
    }
    fn delete(&self, key: &str) -> bool {
        let f = self.file(key);
        !std::path::Path::new(&f).exists() || std::fs::remove_file(f).is_ok()
    }
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        if expired_ttl(ttl) {
            return self.delete(key);
        }
        let file = self.file(key);
        let expires = expiry(ttl, self.default_lifetime).map(|e| e as i64).unwrap_or(0);
        let data = format!("{expires}\n{}\n{}", crate::control::rawurlencode(key), value.to_serialized());
        if let Some(dir) = std::path::Path::new(&file).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // write to a temp file and rename it, as FilesystemCommonTrait::write() does
        let tmp = format!("{}{}.tmp", self.directory, crate::forms::sudo_mode_password_field::uniqid());
        std::fs::write(&tmp, data).is_ok() && std::fs::rename(&tmp, &file).is_ok()
    }
    fn clear(&self) -> bool {
        self.files().into_iter().all(|f| std::fs::remove_file(f).is_ok())
    }
    /// FilesystemTrait::prune(): delete the expired files
    fn prune(&self) -> Option<bool> {
        let mut ok = true;
        for f in self.files() {
            let Ok(data) = std::fs::read_to_string(&f) else { continue };
            let expires: f64 = data.split('\n').next().and_then(|e| e.parse().ok()).unwrap_or(0.0);
            if expires != 0.0 && expires <= now() {
                ok &= std::fs::remove_file(&f).is_ok();
            }
        }
        Some(ok)
    }
}

/// Symfony ChainAdapter: the first pool that has an item answers; a hit in a later pool is saved back to
/// the earlier ones
pub struct ChainCache {
    /// The pools, in lookup order.
    pub pools: Vec<Box<dyn CacheInterface>>,
}

impl ChainCache {
    /// A chain over the given pools (first one answers first).
    pub fn new(pools: Vec<Box<dyn CacheInterface>>) -> ChainCache {
        ChainCache { pools }
    }
}

impl CacheInterface for ChainCache {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        for (i, pool) in self.pools.iter().enumerate() {
            if pool.has(key) {
                let v = pool.get(key, PhpValue::Null);
                for earlier in &self.pools[..i] {
                    earlier.set(key, v.clone(), None);
                }
                return v;
            }
        }
        default
    }
    fn has(&self, key: &str) -> bool {
        self.pools.iter().any(|p| p.has(key))
    }
    fn delete(&self, key: &str) -> bool {
        self.pools.iter().fold(true, |ok, p| p.delete(key) && ok)
    }
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        self.pools.iter().fold(true, |ok, p| p.set(key, value.clone(), ttl) && ok)
    }
    fn clear(&self) -> bool {
        self.pools.iter().fold(true, |ok, p| p.clear() && ok)
    }
    fn prune(&self) -> Option<bool> {
        Some(self.pools.iter().fold(true, |ok, p| p.prune().unwrap_or(true) && ok))
    }
    fn reset(&self) {
        self.pools.iter().for_each(|p| p.reset());
    }
}

/// Symfony Psr16Cache over one of the symfony/cache adapters (MemcachedAdapter, RedisAdapter): the
/// pool is used by one request at a time. An invalid key (an InvalidArgumentException in PHP) reads
/// as a miss and fails the writes.
pub struct Psr16Pool<B: symfony_cache::Backend<Value = PhpValue>> {
    cache: Mutex<symfony_cache::Psr16Cache<B>>,
}

impl<B: symfony_cache::Backend<Value = PhpValue>> Psr16Pool<B> {
    /// Wraps a symfony/cache adapter in a `Psr16Cache`.
    pub fn new(pool: symfony_cache::AbstractAdapter<B>) -> Psr16Pool<B> {
        Psr16Pool { cache: Mutex::new(symfony_cache::Psr16Cache::new(pool)) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut symfony_cache::Psr16Cache<B>) -> T) -> T {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut c)
    }
}

impl<B: symfony_cache::Backend<Value = PhpValue>> CacheInterface for Psr16Pool<B> {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        self.with(|c| c.get(key, Some(default.clone())).ok().flatten().unwrap_or(default))
    }
    fn has(&self, key: &str) -> bool {
        self.with(|c| c.has(key).unwrap_or(false))
    }
    fn delete(&self, key: &str) -> bool {
        self.with(|c| c.delete(key).unwrap_or(false))
    }
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        self.with(|c| c.set(key, Some(value), ttl).unwrap_or(false))
    }
    fn set_multiple(&self, items: &[(String, PhpValue)], ttl: Option<i64>) -> bool {
        let values: Vec<(String, Option<PhpValue>)> = items.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect();
        self.with(|c| c.set_multiple(&values, ttl).unwrap_or(false))
    }
    fn get_multiple(&self, keys: &[String], default: PhpValue) -> Vec<(String, PhpValue)> {
        self.with(|c| match c.get_multiple(keys, Some(default.clone())) {
            Ok(v) => v.into_iter().map(|(k, v)| (k, v.unwrap_or(PhpValue::Null))).collect(),
            Err(_) => vec![],
        })
    }
    fn clear(&self) -> bool {
        self.with(|c| c.clear())
    }
    fn delete_multiple(&self, keys: &[String]) -> bool {
        self.with(|c| c.delete_multiple(keys).unwrap_or(false))
    }
    fn prune(&self) -> Option<bool> {
        Some(self.with(|c| c.prune()))
    }
    fn reset(&self) {
        self.with(|c| c.reset())
    }
}

/// the PHP values the symfony/cache pools store
impl symfony_cache::CacheValue for PhpValue {
    fn serialize(&self) -> Option<Vec<u8>> {
        let mut b = vec![];
        self.serialize_bytes(&mut b);
        Some(b)
    }
    fn unserialize(bytes: &[u8]) -> Option<Self> {
        crate::php_serialize::unserialize_bytes(bytes)
    }
    fn null() -> Self {
        PhpValue::Null
    }
    fn php_false() -> Self {
        PhpValue::Bool(false)
    }
    fn from_php_string(s: &str) -> Self {
        PhpValue::Str(s.to_string())
    }
    fn to_php_string(&self) -> String {
        PhpValue::to_php_string(self)
    }
    /// CacheItem::unpack(): a ValueWrapper (class "\xA9", `[$pack => $value] + $tags`) gives its value and
    /// metadata, as does the pre-6.1 one-item array with a 10-byte "\x9D…\0…\x5F" key
    fn unpack(self) -> (Self, symfony_cache::cache_item::Metadata) {
        use crate::php_serialize::{php_bytes_to_string, php_string_to_bytes, Key};
        use symfony_cache::cache_item::Metadata;
        let key_bytes = |k: &Key| match k {
            Key::Int(i) => i.to_string().into_bytes(),
            Key::Str(s) => php_string_to_bytes(s).into_owned(),
        };
        match self {
            PhpValue::Object(class, body) if class == php_bytes_to_string(b"\xA9") => {
                let mut b = b"a:".to_vec();
                b.extend_from_slice(&php_string_to_bytes(&body));
                match crate::php_serialize::unserialize_bytes(&b) {
                    Some(PhpValue::Array(mut a)) if !a.is_empty() => {
                        let (pack, value) = a.remove(0);
                        let tags = a.into_iter().map(|(_, t)| t.to_php_string()).collect();
                        let metadata = Metadata::from_wrapper(&key_bytes(&pack), tags).unwrap_or_default();
                        (value, metadata)
                    }
                    _ => (PhpValue::Object(class, body), Metadata::default()),
                }
            }
            PhpValue::Array(a) if a.len() == 1 => match Metadata::from_bc_key(&key_bytes(&a[0].0)) {
                Some(metadata) => (a.into_iter().next().unwrap().1, metadata),
                None => (PhpValue::Array(a), Metadata::default()),
            },
            v => (v, Metadata::default()),
        }
    }
}

#[cfg(test)]
mod unpack_tests {
    use crate::php_serialize::PhpValue;
    use symfony_cache::cache_item::Metadata;
    use symfony_cache::marshaller::default_marshaller::CacheValue;

    /// serialize(new ValueWrapper('hi', ['expiry' => 1700000000, 'ctime' => 25, 'tags' => ['t1' => 't1']])) of PHP
    #[test]
    fn value_wrapper_metadata() {
        let hex = "4f3a313a22a9223a323a7b733a363a22794d1603e81a223b733a323a226869223b733a323a227431223b733a323a227431223b7d";
        let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let v = crate::php_serialize::unserialize_bytes(&bytes).unwrap();
        let (value, metadata) = v.unpack();
        assert_eq!(value, PhpValue::Str("hi".into()));
        assert_eq!(metadata, Metadata { expiry: Some(1700000000), ctime: Some(25), tags: Some(vec!["t1".into()]) });
    }
}
