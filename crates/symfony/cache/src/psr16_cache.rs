//! `Symfony\Component\Cache\Psr16Cache`: the PSR-16 face of a PSR-6 pool. An `Err` is the
//! InvalidArgumentException it throws (an invalid key).

use crate::adapter::abstract_adapter::{AbstractAdapter, Backend};
use crate::cache_item::CacheItem;

/// `Psr16Cache`: a PSR-16 cache over a PSR-6 pool.
pub struct Psr16Cache<B: Backend> {
    /// The PSR-6 pool.
    pub pool: AbstractAdapter<B>,
    /// whether the cache item prototype was made (by the first get())
    has_prototype: bool,
}

impl<B: Backend> Psr16Cache<B> {
    /// `new Psr16Cache($pool)`.
    pub fn new(pool: AbstractAdapter<B>) -> Psr16Cache<B> {
        Psr16Cache { pool, has_prototype: false }
    }

    /// createCacheItem($key, $value): the first one fetches the key, to make the prototype
    fn create_cache_item(&mut self, key: &str, value: Option<B::Value>) -> Result<CacheItem<B::Value>, String> {
        if !self.has_prototype {
            self.get(key, None)?;
        }
        Ok(CacheItem { key: key.to_string(), value, is_hit: false, expiry: None, metadata: Default::default(), is_taggable: false })
    }

    /// get($key, $default)
    pub fn get(&mut self, key: &str, default: Option<B::Value>) -> Result<Option<B::Value>, String> {
        let item = self.pool.get_item(key)?;
        self.has_prototype = true;
        Ok(if item.is_hit() { item.get() } else { default })
    }

    /// set($key, $value, $ttl)
    pub fn set(&mut self, key: &str, value: Option<B::Value>, ttl: Option<i64>) -> Result<bool, String> {
        let mut item = self.create_cache_item(key, value)?;
        if ttl.is_some() {
            item.expires_after(ttl);
        }
        self.pool.save(item)
    }

    /// delete($key)
    pub fn delete(&mut self, key: &str) -> Result<bool, String> {
        self.pool.delete_item(key)
    }

    /// clear()
    pub fn clear(&mut self) -> bool {
        self.pool.clear("")
    }

    /// getMultiple($keys, $default): in the order of the pool's items (hits first)
    pub fn get_multiple(&mut self, keys: &[String], default: Option<B::Value>) -> Result<Vec<(String, Option<B::Value>)>, String> {
        let items = self.pool.get_items(keys)?;
        Ok(items.into_iter().map(|(key, item)| (key, if item.is_hit() { item.pack() } else { default.clone() })).collect())
    }

    /// setMultiple($values, $ttl)
    pub fn set_multiple(&mut self, values: &[(String, Option<B::Value>)], ttl: Option<i64>) -> Result<bool, String> {
        let mut items: Vec<CacheItem<B::Value>> = vec![];
        for (key, value) in values {
            let item = self.create_cache_item(key, value.clone())?;
            match items.iter_mut().find(|i| i.key == *key) {
                Some(e) => *e = item,
                None => items.push(item),
            }
        }
        let mut ok = true;
        for mut item in items {
            if ttl.is_some() {
                item.expires_after(ttl);
            }
            ok = self.pool.save_deferred(item) && ok;
        }
        Ok(self.pool.commit()? && ok)
    }

    /// deleteMultiple($keys)
    pub fn delete_multiple(&mut self, keys: &[String]) -> Result<bool, String> {
        self.pool.delete_items(keys)
    }

    /// has($key)
    pub fn has(&mut self, key: &str) -> Result<bool, String> {
        self.pool.has_item(key)
    }

    /// prune(): the adapters here aren't PruneableInterface
    pub fn prune(&mut self) -> bool {
        false
    }

    /// reset()
    pub fn reset(&mut self) {
        self.pool.reset();
    }
}
