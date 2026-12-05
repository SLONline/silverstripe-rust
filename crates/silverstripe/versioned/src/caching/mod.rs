//! `SilverStripe\Versioned\Caching`: the PSR-16 caches of the site wrapped so that every key is specific to
//! the Versioned reading mode (versionedcache.yml: CacheFactory → ProxyCacheFactory with VersionedCacheAdapter).

pub mod proxy_cache_adapter;
pub mod proxy_cache_factory;
pub mod versioned_cache_adapter;

/// Psr\SimpleCache\CacheInterface (framework Core\Cache)
pub use framework::core::cache::CacheInterface;
