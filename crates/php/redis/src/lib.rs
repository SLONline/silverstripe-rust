//! The `\Redis` client of the phpredis extension (6.x), as far as Symfony's RedisAdapter uses it: one
//! node over TCP or a Unix socket, AUTH (password or ACL), SELECT, pipelines and the commands of the
//! cache (GET, MGET, SET, SETEX, EXISTS, DEL, UNLINK, SCAN, FLUSHDB, INFO), with the return values
//! phpredis gives (true/false, ints, false for a missing key) and its RedisException messages.

pub mod redis;
pub mod redis_array;
pub mod redis_cluster;
pub mod redis_sentinel;
pub mod tls;

pub use redis::{Redis, Reply};
