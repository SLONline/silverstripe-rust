//! `SilverStripe\Versioned\Caching\ProxyCacheAdapter`: a cache that maps every key to a key ID (getKeyID())
//! before handing it to the wrapped pool.

use framework::php_serialize::PhpValue;

use super::CacheInterface;

/// getKeyID(): the key in the pool
pub trait KeyId {
    /// `getKeyID($key)`.
    fn get_key_id(&self, key: &str) -> String;
}

/// `ProxyCacheAdapter`: a cache over a pool with the keys mapped by `key_id`.
pub struct ProxyCacheAdapter<K: KeyId> {
    /// The wrapped pool.
    pub pool: Box<dyn CacheInterface>,
    /// The key mapping.
    pub key_id: K,
}

impl<K: KeyId> ProxyCacheAdapter<K> {
    /// `new ProxyCacheAdapter($pool)` with the key mapping of the subclass.
    pub fn new(pool: Box<dyn CacheInterface>, key_id: K) -> Self {
        ProxyCacheAdapter { pool, key_id }
    }

    /// getKeyIDs()
    fn get_key_ids(&self, keys: &[String]) -> Vec<String> {
        keys.iter().map(|k| self.key_id.get_key_id(k)).collect()
    }
}

impl<K: KeyId> CacheInterface for ProxyCacheAdapter<K> {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        self.pool.get(&self.key_id.get_key_id(key), default)
    }

    fn has(&self, key: &str) -> bool {
        self.pool.has(&self.key_id.get_key_id(key))
    }

    fn delete(&self, key: &str) -> bool {
        self.pool.delete(&self.key_id.get_key_id(key))
    }

    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        self.pool.set(&self.key_id.get_key_id(key), value, ttl)
    }

    /// Map associative item keys to ids
    fn set_multiple(&self, items: &[(String, PhpValue)], ttl: Option<i64>) -> bool {
        let mut by_id: Vec<(String, PhpValue)> = vec![];
        for (k, v) in items {
            let id = self.key_id.get_key_id(k);
            match by_id.iter_mut().find(|(i, _)| *i == id) {
                Some(e) => e.1 = v.clone(),
                None => by_id.push((id, v.clone())),
            }
        }
        self.pool.set_multiple(&by_id, ttl)
    }

    /// the pool's values in key order, combined back with the original keys
    fn get_multiple(&self, keys: &[String], default: PhpValue) -> Vec<(String, PhpValue)> {
        let ids = self.get_key_ids(keys);
        let items = self.pool.get_multiple(&ids, default.clone());
        // `isset($itemsByID[$keyID])`: a null value is the default
        let values: Vec<PhpValue> = ids
            .iter()
            .map(|id| items.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone()).filter(|v| !v.is_null()).unwrap_or(default.clone()))
            .collect();
        // array_combine(): a later duplicate key wins
        let mut out: Vec<(String, PhpValue)> = vec![];
        for (k, v) in keys.iter().zip(values) {
            match out.iter_mut().find(|(x, _)| x == k) {
                Some(e) => e.1 = v,
                None => out.push((k.clone(), v)),
            }
        }
        out
    }

    fn clear(&self) -> bool {
        self.pool.clear()
    }

    fn delete_multiple(&self, keys: &[String]) -> bool {
        self.pool.delete_multiple(&self.get_key_ids(keys))
    }

    /// prune(): false when the pool can't be pruned
    fn prune(&self) -> Option<bool> {
        Some(self.pool.prune().unwrap_or(false))
    }

    fn reset(&self) {
        self.pool.reset()
    }
}
