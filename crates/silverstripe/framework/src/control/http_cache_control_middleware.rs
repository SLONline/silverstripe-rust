//! The per-request HTTPCacheControlMiddleware singleton as the request handling in cms/controller.rs uses
//! it: code run during a request forces the cache off (Form::forTemplate(), a redirect, a nested
//! Director::test() such as ErrorPage::writeStaticPage(), whose 404 leaves the singleton disabled).
//! The class itself is control/middleware/http_cache_control_middleware.rs.

pub use super::middleware::http_cache_control_middleware::HTTPCacheControlMiddleware as Middleware;
use super::middleware::http_cache_control_middleware::{LEVEL_FORCED, STATE_DISABLED};

/// Static access to the per-request HTTPCacheControlMiddleware singleton.
pub struct HTTPCacheControlMiddleware;

impl HTTPCacheControlMiddleware {
    /// HTTPCacheControlMiddleware::singleton()->disableCache(true)
    pub fn disable_cache_forced() {
        Middleware::with_singleton(|m| {
            m.disable_cache(true);
        });
    }

    /// whether the singleton's cache was force-disabled since the last call (the singleton is reset)
    pub fn take_forced_disabled() -> bool {
        let forced = Middleware::with_singleton(|m| m.get_state() == STATE_DISABLED && m.forcing_level_of() >= LEVEL_FORCED);
        Middleware::reset();
        forced
    }
}
