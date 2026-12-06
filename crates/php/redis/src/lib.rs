//! The `\Redis` client of the phpredis extension (6.1.0): one node over TCP, TLS or a Unix socket.
//! [`Redis::call_method`] runs any of its methods over PHP values ([`zval::Zval`]) with the commands,
//! reply conversions, options (serializer, prefix, scan, reply literal …), MULTI and pipelines of
//! phpredis; the typed API of [`Redis`] serves the Rust callers (Symfony Cache).

pub mod cluster_methods;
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

use redis::Res;
use redis_array::RedisArray;
use redis_cluster::RedisCluster;
use redis_sentinel::RedisSentinel;
use zval::Zval;

/// an object of one of phpredis' classes for the PHP-value API: `new $class(...$args)` and its
/// method calls
pub enum Object {
    /// `\Redis`.
    Redis(Box<Redis>),
    /// `\RedisSentinel`.
    Sentinel(Box<RedisSentinel>),
    /// `\RedisArray` (None when its constructor failed: every method returns false).
    Array(Option<Box<RedisArray>>),
    /// `\RedisCluster`.
    Cluster(Box<RedisCluster>),
}

impl Object {
    /// `new $class(...$args)`: the object (or the exception) and the warnings of its constructor
    pub fn construct(class: &str, args: &[Zval]) -> (Res<Object>, Vec<String>) {
        if class.eq_ignore_ascii_case("rediscluster") {
            let (r, w) = RedisCluster::construct(args);
            return (r.map(|c| Object::Cluster(Box::new(c))), w);
        }
        match Self::construct_other(class, args) {
            Ok((o, w)) => (Ok(o), w),
            Err(e) => (Err(e), vec![]),
        }
    }

    fn construct_other(class: &str, args: &[Zval]) -> Res<(Object, Vec<String>)> {
        match class.to_ascii_lowercase().as_str() {
            "redissentinel" => {
                let (_, a) = methods::check_args("RedisSentinel", "__construct", args)?;
                let mut s = RedisSentinel::construct(&a.v[0])?;
                let w = s.take_warnings();
                Ok((Object::Sentinel(Box::new(s)), w))
            }
            "redisarray" => {
                let (_, a) = methods::check_args("RedisArray", "__construct", args)?;
                let ra = RedisArray::construct(&a.v[0], &a.v[1])?;
                Ok((Object::Array(ra.map(Box::new)), vec![]))
            }
            _ => {
                let mut r = Redis::new();
                let mut args = args.to_vec();
                r.call_method("__construct", &mut args)?;
                let w = std::mem::take(&mut r.warnings);
                Ok((Object::Redis(Box::new(r)), w))
            }
        }
    }

    /// `$object->$name(...$args)`
    pub fn call_method(&mut self, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        match self {
            Object::Redis(r) => r.call_method(name, args),
            Object::Sentinel(s) => s.call_method(name, args),
            Object::Array(a) => RedisArray::call_method_of(a.as_deref_mut(), name, args),
            Object::Cluster(c) => c.call_method(name, args),
        }
    }

    /// the warnings (E_WARNING) of the last call
    pub fn take_warnings(&mut self) -> Vec<String> {
        match self {
            Object::Redis(r) => std::mem::take(&mut r.warnings),
            Object::Sentinel(s) => s.take_warnings(),
            Object::Array(a) => a.as_mut().map(|a| a.take_warnings()).unwrap_or_default(),
            Object::Cluster(c) => c.take_warnings(),
        }
    }
}
