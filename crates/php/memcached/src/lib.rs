//! The PHP `memcached` extension (php-memcached 3.4 on libmemcached-awesome 1.1): the `\Memcached`
//! client Symfony's MemcachedAdapter talks to, its value flags and FastLZ compression, and libmemcached's
//! server selection (weighted ketama), so items are stored exactly as PHP stores them.

pub mod fastlz;
pub mod memcached;

pub use memcached::{Memcached, OptValue};
