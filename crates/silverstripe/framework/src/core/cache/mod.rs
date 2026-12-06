//! `SilverStripe\Core\Cache`: the PSR-16 caches of the site and the factories that build them
//! (_config/cache.yml: CacheFactory → DefaultCacheFactory with `directory: TEMP_PATH`).

pub mod adapters;
pub mod factories;
pub mod rate_limiter;

pub use adapters::{ArrayCache, ChainCache, FilesystemCache, Psr16Pool};
pub use factories::{
    cache_args, ApcuCacheFactory, CacheArgs, CacheFactory, DefaultCacheFactory, FilesystemCacheFactory, InMemoryCacheFactory, ManifestCacheFactory,
    MemcachedCacheFactory, RedisCacheFactory,
};

use crate::php_serialize::PhpValue;

/// Psr\SimpleCache\CacheInterface (+ Symfony PruneableInterface / ResettableInterface)
pub trait CacheInterface {
    /// `get($key, $default)`: the cached value, or `default` on a miss.
    fn get(&self, key: &str, default: PhpValue) -> PhpValue;
    /// `has($key)`: whether the key holds an unexpired value.
    fn has(&self, key: &str) -> bool;
    /// `delete($key)`: removes the item; false on failure.
    fn delete(&self, key: &str) -> bool;
    /// `set($key, $value, $ttl)`: stores the value (None: the pool's default lifetime).
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool;
    /// `setMultiple($values, $ttl)`: sets each item; true when all were saved.
    fn set_multiple(&self, items: &[(String, PhpValue)], ttl: Option<i64>) -> bool {
        items.iter().all(|(k, v)| self.set(k, v.clone(), ttl))
    }
    /// the values of the keys (the default for a missing one), in key order
    fn get_multiple(&self, keys: &[String], default: PhpValue) -> Vec<(String, PhpValue)> {
        keys.iter().map(|k| (k.clone(), self.get(k, default.clone()))).collect()
    }
    /// `clear()`: removes every item of the pool.
    fn clear(&self) -> bool;
    /// `deleteMultiple($keys)`: deletes each key; true when all were deleted.
    fn delete_multiple(&self, keys: &[String]) -> bool {
        keys.iter().all(|k| self.delete(k))
    }
    /// PruneableInterface::prune() (None: the pool can't be pruned)
    fn prune(&self) -> Option<bool> {
        None
    }
    /// ResettableInterface::reset()
    fn reset(&self) {}
}

/// a pool shared between its users (APCu's shared memory, a service the Injector hands out more than once)
impl<T: CacheInterface + ?Sized> CacheInterface for std::sync::Arc<T> {
    fn get(&self, key: &str, default: PhpValue) -> PhpValue {
        (**self).get(key, default)
    }
    fn has(&self, key: &str) -> bool {
        (**self).has(key)
    }
    fn delete(&self, key: &str) -> bool {
        (**self).delete(key)
    }
    fn set(&self, key: &str, value: PhpValue, ttl: Option<i64>) -> bool {
        (**self).set(key, value, ttl)
    }
    fn clear(&self) -> bool {
        (**self).clear()
    }
    fn prune(&self) -> Option<bool> {
        (**self).prune()
    }
    fn reset(&self) {
        (**self).reset()
    }
}

/// SilverStripe\Core\Cache\MemberCacheFlusher
pub trait MemberCacheFlusher {
    /// flushMemberCache($memberIDs = null)
    fn flush_member_cache(&self, member_ids: Option<&[i64]>);
}

/// Psr\SimpleCache key validation (CacheItem::validateKey): reserved characters `{}()/\@:` and the empty key
pub fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("Cache key length must be greater than zero.".into());
    }
    if let Some(c) = key.chars().find(|c| "{}()/\\@:".contains(*c)) {
        return Err(format!("Cache key \"{key}\" contains reserved characters \"{{}}()/\\@:\" ({c})."));
    }
    Ok(())
}

/// TEMP_PATH (includes/constants.php): SS_TEMP_PATH (relative to the base path), else TempFolder::getTempFolder()
pub fn temp_path(base_path: &str) -> String {
    if let Some(p) = env_str("SS_TEMP_PATH").filter(|p| !p.is_empty()) {
        return if p.starts_with('/') { p } else { format!("{base_path}/{p}") };
    }
    temp_folder(base_path)
}

/// TempFolder::getTempFolder(): `<parent>/<user>-<php version>`, created when missing
pub fn temp_folder(base_path: &str) -> String {
    let version: String = php_version().chars().map(|c| if c.is_alphanumeric() || "_-.+".contains(c) { c } else { '-' }).collect();
    let sub = format!("{}/{}-{version}", temp_parent_folder(base_path), temp_folder_username());
    let _ = std::fs::create_dir(&sub);
    sub
}

/// TempFolder::getTempFolderUsername()
pub fn temp_folder_username() -> String {
    // SAFETY: getpwuid/getuid read the process' own passwd entry
    let posix = unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_name.is_null() { None } else { Some(std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()) }
    };
    let user = posix
        .filter(|u| !u.is_empty())
        .or_else(|| ["APACHE_RUN_USER", "USER", "USERNAME"].iter().find_map(|n| env_str(n).filter(|u| !u.is_empty())))
        .unwrap_or_else(|| "unknown".into());
    user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect()
}

/// TempFolder::getTempParentFolder(): `<base>/silverstripe-cache` when it exists, else the namespaced folder
/// in the system temp, else a new `<base>/silverstripe-cache`
fn temp_parent_folder(base_path: &str) -> String {
    let local = format!("{base_path}/silverstripe-cache");
    if std::path::Path::new(&local).exists() {
        return local;
    }
    let sys = std::env::temp_dir().to_string_lossy().trim_end_matches('/').to_string();
    let temp = format!("{sys}/silverstripe-cache{}", base_path.replace([' ', '/', ':', '\\'], "-"));
    if std::fs::create_dir_all(&temp).is_ok() || std::path::Path::new(&temp).is_dir() {
        return temp;
    }
    let _ = std::fs::create_dir_all(&local);
    local
}

fn env_str(name: &str) -> Option<String> {
    crate::core::environment::Environment::get_env(name).map(|v| v.to_php_string())
}

/// PHP_VERSION of the reference install (the temp folder name carries it)
fn php_version() -> String {
    std::env::var("SS_PHP_VERSION").unwrap_or_else(|_| "8.4.0".into())
}
