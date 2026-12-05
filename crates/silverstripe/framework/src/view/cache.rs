//! `<% cached %>` partial cache – SSTemplateEngine::getPartialCacheStore()
//! (`Psr\SimpleCache\CacheInterface.cacheblock`, defaultLifetime 600 s).
//!
//! The cache lives in the process (PHP keeps it in TEMP_PATH); a restart is a flush.

use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

const LIFETIME: Duration = Duration::from_secs(600);
const MAX_ENTRIES: usize = 10_000;

#[derive(Default)]
pub struct PartialCache {
    entries: RwLock<HashMap<String, (Instant, String)>>,
}

impl PartialCache {
    pub fn get(&self, key: &str) -> Option<String> {
        let e = self.entries.read().unwrap();
        e.get(key).filter(|(t, _)| t.elapsed() < LIFETIME).map(|(_, v)| v.clone())
    }

    pub fn set(&self, key: String, value: String) {
        let mut e = self.entries.write().unwrap();
        if e.len() >= MAX_ENTRIES {
            e.retain(|_, (t, _)| t.elapsed() < LIFETIME);
            if e.len() >= MAX_ENTRIES {
                e.clear();
            }
        }
        e.insert(key, (Instant::now(), value));
    }

    /// SSTemplateEngine::flushCacheBlockCache()
    pub fn clear(&self) {
        self.entries.write().unwrap().clear();
    }
}
