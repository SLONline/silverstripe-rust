//! `SilverStripe\Versioned\Caching\VersionedCacheAdapter`: keys suffixed with the md5 of the reading mode.

use md5::{Digest, Md5};

use super::proxy_cache_adapter::{KeyId, ProxyCacheAdapter};
use super::CacheInterface;

/// getKeyID() of VersionedCacheAdapter: the reading mode (`Versioned::get_reading_mode()`) of the request
pub struct VersionedKeyId {
    /// The reading mode of the request (`None` or empty: the keys stay as they are).
    pub reading_mode: Option<String>,
}

impl KeyId for VersionedKeyId {
    fn get_key_id(&self, key: &str) -> String {
        match self.reading_mode.as_deref().filter(|s| !s.is_empty() && *s != "0") {
            Some(state) => {
                let hash: String = Md5::digest(state.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
                format!("{key}_{hash}")
            }
            None => key.to_string(),
        }
    }
}

/// `SilverStripe\Versioned\Caching\VersionedCacheAdapter`.
pub type VersionedCacheAdapter = ProxyCacheAdapter<VersionedKeyId>;

/// new VersionedCacheAdapter($pool) for a reading mode
pub fn create(pool: Box<dyn CacheInterface>, reading_mode: Option<String>) -> VersionedCacheAdapter {
    ProxyCacheAdapter::new(pool, VersionedKeyId { reading_mode })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the key IDs PHP gives (`$key . '_' . md5($mode)`)
    #[test]
    fn key_ids_match_php() {
        let id = |m: Option<&str>| VersionedKeyId { reading_mode: m.map(String::from) }.get_key_id("k");
        assert_eq!(id(Some("Stage.Stage")), "k_d16d371ce15342ef977b37e4a70f3a9d");
        assert_eq!(id(Some("Stage.Live")), "k_d01c38119b7c52b015a4d42f87d6fff7");
        assert_eq!(id(Some("Archive.2024-01-01 00:00:00.Live")), "k_3e7fd74c2b58c80720d8178cac629c1e");
        assert_eq!(id(None), "k");
    }
}
