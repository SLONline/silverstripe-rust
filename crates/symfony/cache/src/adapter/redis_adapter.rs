//! `Symfony\Component\Cache\Adapter\RedisAdapter`

use super::abstract_adapter::AbstractAdapter;
use crate::marshaller::default_marshaller::CacheValue;
use crate::traits::redis_trait::{self, RedisClient, RedisBackend};

/// RedisAdapter
pub type RedisAdapter<V> = AbstractAdapter<RedisBackend<V>>;

/// new RedisAdapter($redis, $namespace, $defaultLifetime)
pub fn new<V: CacheValue>(redis: RedisClient, namespace: &str, default_lifetime: i64) -> Result<RedisAdapter<V>, String> {
    redis_trait::init(redis, namespace, default_lifetime)
}
