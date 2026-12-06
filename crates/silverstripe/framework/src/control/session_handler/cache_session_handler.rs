//! SilverStripe\Control\SessionHandler\CacheSessionHandler – sessions in a PSR-16 cache
//! (`CacheInterface.session-handler`)

use std::sync::{Arc, OnceLock};

use super::abstract_session_handler::AbstractSessionHandler;
use super::SessionHandlerInterface;
use crate::core::cache::CacheInterface;
use crate::php_serialize::PhpValue;

/// PHP class name of `CacheSessionHandler`.
pub const CLASS: &str = "SilverStripe\\Control\\SessionHandler\\CacheSessionHandler";

static SESSION_HANDLER_CACHE: OnceLock<Arc<crate::control::rate_limit::RateLimiter>> = OnceLock::new();

/// `SilverStripe\Control\SessionHandler\CacheSessionHandler`: sessions stored in a cache.
pub struct CacheSessionHandler {
    cache: crate::control::rate_limit::SharedCache,
}

impl CacheSessionHandler {
    /// __construct($cache)
    pub fn new(cache: crate::control::rate_limit::SharedCache) -> CacheSessionHandler {
        CacheSessionHandler { cache }
    }

    /// Injector::inst()->get(CacheSessionHandler::class): the `CacheInterface.session-handler` service
    /// (an in-memory cache of the server process; SS_SESSION_CACHE_FACTORY picks it in PHP)
    pub fn service() -> CacheSessionHandler {
        let cache = SESSION_HANDLER_CACHE.get_or_init(Default::default).clone();
        CacheSessionHandler::new(cache)
    }
}

impl SessionHandlerInterface for CacheSessionHandler {
    fn open(&mut self, _path: &str, _name: &str) -> bool {
        // No action is required to open the session.
        true
    }

    fn close(&mut self) -> bool {
        // No action is required to close the session.
        true
    }

    fn destroy(&mut self, id: &str) -> bool {
        self.cache.delete(id);
        true
    }

    fn gc(&mut self, _max_lifetime: i64) -> Option<i64> {
        // No action required - the cache handles GC itself.
        Some(0)
    }

    fn read(&mut self, id: &str) -> Result<Option<Vec<u8>>, String> {
        AbstractSessionHandler::check_session_id(id)?;
        Ok(Some(self.cache.get(id, PhpValue::Null).to_php_string().into_bytes()))
    }

    fn write(&mut self, id: &str, data: &[u8]) -> bool {
        self.cache.set(id, PhpValue::Str(String::from_utf8_lossy(data).into_owned()), Some(AbstractSessionHandler::get_lifetime()))
    }

    fn validate_id(&mut self, id: &str) -> bool {
        self.cache.has(id)
    }

    fn update_timestamp(&mut self, id: &str, data: &[u8]) -> bool {
        // The cache interface doesn't let us just update TTL, so we have to set the data at the same time.
        self.write(id, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_in_the_cache() {
        let mut h = CacheSessionHandler::new(Arc::new(crate::control::rate_limit::RateLimiter::default()));
        let id = "abcdefghijklmnopqrstuvwxyz";
        assert_eq!(h.read(id), Ok(Some(vec![])));
        assert!(!h.validate_id(id));
        assert!(h.write(id, b"a|i:1;"));
        assert!(h.validate_id(id));
        assert_eq!(h.read(id), Ok(Some(b"a|i:1;".to_vec())));
        assert!(h.destroy(id));
        assert!(!h.validate_id(id));
        assert!(h.read("x").is_err());
    }
}
