//! symfony/cache 7.4: the PSR-6 pools of the in-memory cache factories (AbstractAdapter with its
//! namespace versioning, MemcachedAdapter, RedisAdapter), the PSR-16 wrapper Silverstripe uses
//! (Psr16Cache) and the DefaultMarshaller, over a value type the caller supplies (`CacheValue`).

pub mod adapter;
pub mod cache_item;
pub mod marshaller;
pub mod php_functions;
pub mod psr16_cache;
pub mod traits;

pub use adapter::abstract_adapter::{AbstractAdapter, Backend, SaveResult};
pub use cache_item::CacheItem;
pub use marshaller::default_marshaller::{CacheValue, DefaultMarshaller};
pub use psr16_cache::Psr16Cache;
