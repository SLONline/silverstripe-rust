//! The `CacheInterface.RateLimiter` service: an in-memory cache with expiring entries (one per server
//! process, shared by its threads)

use crate::core::cache::CacheInterface;
use crate::php_serialize::PhpValue;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// a cache shared between threads (the `CacheInterface.*` services kept per server process)
pub type SharedCache = Arc<dyn CacheInterface + Send + Sync>;

#[derive(Default)]
/// The in-memory `CacheInterface.RateLimiter` cache: entries with an expiry timestamp.
pub struct RateLimiter {
    /// key -> (value, expiry timestamp; 0 never expires)
    items: Mutex<HashMap<String, (PhpValue, i64)>>,
}

static SERVICE: OnceLock<Arc<RateLimiter>> = OnceLock::new();

impl RateLimiter {
    /// Injector::inst()->create(CacheInterface::class . '.RateLimiter'): one cache of the process
    pub fn service() -> SharedCache {
        SERVICE.get_or_init(|| Arc::new(RateLimiter::default())).clone()
    }

    fn live(&self, key: &str) -> Option<PhpValue> {
        let now = chrono::Utc::now().timestamp();
        let mut items = self.items.lock().unwrap();
        match items.get(key) {
            Some((v, exp)) if *exp == 0 || *exp > now => Some(v.clone()),
            Some(_) => {
                items.remove(key);
                None
            }
            None => None,
        }
    }
}

impl CacheInterface for RateLimiter {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        self.live(key).unwrap_or(default)
    }

    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        let now = chrono::Utc::now().timestamp();
        let mut items = self.items.lock().unwrap();
        match ttl {
            // PSR-16: a ttl of 0 or less deletes the item
            Some(t) if t <= 0 => {
                items.remove(key);
            }
            Some(t) => {
                items.insert(key.to_string(), (value, now + t));
            }
            None => {
                items.insert(key.to_string(), (value, 0));
            }
        }
        true
    }

    fn has(&self, key: &str) -> bool {
        self.live(key).is_some()
    }

    fn delete(&self, key: &str) -> bool {
        self.items.lock().unwrap().remove(key);
        true
    }

    fn clear(&self) -> bool {
        self.items.lock().unwrap().clear();
        true
    }
}
