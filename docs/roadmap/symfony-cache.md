# symfony/cache

Classes of `vendor/symfony/cache` (7.4.25) needed by `MemcachedCacheFactory` and `RedisCacheFactory`.
`[x]` = ported 1:1 and verified against PHP (cross test through fake servers in `tools/fake-servers`), `[~]` = partly, `[ ]` = missing.
Values are the caller's type (`CacheValue`, `PhpValue` in the framework).

- [x] `Symfony\Component\Cache\Adapter\AbstractAdapter` → `crates/symfony/cache/src/adapter/abstract_adapter.rs` — commit by lifetime, retrying failed saves; no logger, no createSystemCache
- [x] `Symfony\Component\Cache\Traits\AbstractAdapterTrait` → `crates/symfony/cache/src/adapter/abstract_adapter.rs` — getId (xxh128), namespace versioning, clear, deleteItems; withSubNamespace missing
- [x] `Symfony\Component\Cache\Adapter\MemcachedAdapter` → `crates/symfony/cache/src/adapter/memcached_adapter.rs` — createConnection (DSN, host[], options, SASL), encodeKey
- [x] `Symfony\Component\Cache\Adapter\RedisAdapter` → `crates/symfony/cache/src/adapter/redis_adapter.rs`
- [x] `Symfony\Component\Cache\Traits\RedisTrait` → `crates/symfony/cache/src/traits/redis_trait.rs` — createConnection as with the redis extension: \Redis (TCP, unix socket, auth/ACL, dbindex, timeouts, lazy), TLS (`rediss:`, options `ssl[...]`), Sentinel, RedisArray (multiple hosts), RedisCluster; clear and save through every client type. Predis and Relay are different client libraries (Symfony only picks them without the redis extension); their protocol is checked by interop tests in the framework (`redis_cluster_interop`, `redis_sentinel_interop`, `redis_tls_interop`, `redis_array_distribution`)
- [x] `Symfony\Component\Cache\Psr16Cache` → `crates/symfony/cache/src/psr16_cache.rs`
- [x] `Symfony\Component\Cache\CacheItem` → `crates/symfony/cache/src/cache_item.rs` — key, value, expiresAfter, validateKey, getMetadata (ValueWrapper `\xA9` and the pre-6.1 format, verified on a value from PHP), tag() (pools here are not tag-aware, hence LogicException as in PHP); new metadata only arises through Contracts get() with a callback and TagAwareAdapter, which the factories do not use
- [x] `Symfony\Component\Cache\Marshaller\DefaultMarshaller` → `crates/symfony/cache/src/marshaller/default_marshaller.rs` — serialize/unserialize, igbinary_serialize (`$useIgbinarySerialize`) and igbinary_unserialize through `crates/php/igbinary`
