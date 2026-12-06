# Performance

- [Benchmark](02_Benchmark.md): the Rust server against PHP 8.5 with opcache on the installer site.

## Caching

`framework::core::cache` ports the cache factories of `SilverStripe\Core\Cache` on top of a Rust port of the
Symfony Cache adapters (`crates/symfony/cache`). The factories are chosen by the same environment variables and
YAML as in PHP:

| factory | storage |
|---|---|
| `FilesystemCacheFactory` (default) | files under `SS_TEMP_PATH`, in Symfony's format |
| `MemcachedCacheFactory` | Memcached, `SS_MEMCACHED_DSN` |
| `RedisCacheFactory` | Redis, `SS_REDIS_DSN` |
| `InMemoryCacheFactory` | per-process memory, chained in front of the filesystem cache |

The Memcached and Redis clients (`crates/php/memcached`, `crates/php/redis`) are ports of the PHP extensions
`memcached` and `phpredis`: they send the same commands and write the same keys, flags and payloads (PHP
serialize or igbinary, compression), so a PHP and a Rust server can share one cache. Their exact coverage is
in [the roadmap](../../roadmap/php-extensions.md).

`?flush` clears the caches as in PHP. HTTP caching headers (`HTTPCacheControlMiddleware`) behave as described in
the official [Performance](https://docs.silverstripe.org/en/6/developer_guides/performance/) guide.

## Server settings

`WORKERS` (tokio threads) and `BLOCKING` (request threads, also the maximum number of database connections)
are the two knobs of the server; see [Environment variables](../../00_Getting_Started/03_Environment_variables.md).
