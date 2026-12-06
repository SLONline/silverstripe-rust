//! The `\Redis` client of the phpredis extension (6.1.0): one node over TCP, TLS or a Unix socket.
//! [`Redis::call_method`] runs any of its methods over PHP values ([`zval::Zval`]) with the commands,
//! reply conversions, options (serializer, prefix, scan, reply literal …), MULTI and pipelines of
//! phpredis; the typed API of [`Redis`] serves the Rust callers (Symfony Cache).

pub mod methods;
pub mod pool;
pub mod redis;
pub mod redis_array;
pub mod redis_cluster;
pub mod redis_sentinel;
pub mod serial;
pub mod tls;
pub mod zval;

pub use redis::{Redis, Reply};
