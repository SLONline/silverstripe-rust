//! `SilverStripe\Versioned\Caching\ProxyCacheFactory`: DefaultCacheFactory whose caches are wrapped in the
//! configured container (VersionedCacheAdapter) unless a cache disables it.

use super::versioned_cache_adapter;
use super::CacheInterface;

/// the factory args (`container`, `disable-container`)
#[derive(Clone, Debug, Default)]
pub struct ProxyCacheArgs {
    /// `container`: the class the caches are wrapped in.
    pub container: Option<String>,
    /// `disable-container`: the cache is not wrapped.
    pub disable_container: bool,
}

/// The PHP class name of VersionedCacheAdapter.
pub const VERSIONED_CACHE_ADAPTER: &str = "SilverStripe\\Versioned\\Caching\\VersionedCacheAdapter";

/// `ProxyCacheFactory`.
pub struct ProxyCacheFactory {
    /// the factory's constructor args (versionedcache.yml: container VersionedCacheAdapter)
    pub args: ProxyCacheArgs,
}

impl Default for ProxyCacheFactory {
    fn default() -> Self {
        ProxyCacheFactory { args: ProxyCacheArgs { container: Some(VERSIONED_CACHE_ADAPTER.into()), disable_container: false } }
    }
}

impl ProxyCacheFactory {
    /// create($service, $args): the backend (parent::create()) wrapped with the configured proxy
    pub fn create(&self, backend: Box<dyn CacheInterface>, args: &ProxyCacheArgs, reading_mode: Option<String>) -> Result<Box<dyn CacheInterface>, String> {
        // array_merge($this->args, $args)
        let container = args.container.clone().or_else(|| self.args.container.clone());
        let disabled = args.disable_container || self.args.disable_container;
        // Ensure container class is specified and isn't disabled for specific caches
        match container {
            Some(c) if !c.is_empty() && !disabled => {
                if c != VERSIONED_CACHE_ADAPTER {
                    return Err(format!("\"{c}\" is not a valid PSR-16 cache interface"));
                }
                Ok(Box::new(versioned_cache_adapter::create(backend, reading_mode)))
            }
            _ => Ok(backend),
        }
    }
}
