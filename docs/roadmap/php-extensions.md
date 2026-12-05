# PHP extensions

Clients of the PHP extensions the cache factory needs (in the reference PHP: memcached 3.4.0 on libmemcached-awesome 1.1.4; no redis extension, verified through Predis).
`[x]` = ported 1:1 and verified against PHP, `[~]` = partly.

- [~] `Memcached` (php-memcached) → `crates/php/memcached/src/memcached.rs` — options (setOption semantics including result codes), addServers, setSaslAuthData, get/getByKey (also GET_EXTENDED), getMulti/getMultiByKey, set/add/replace/append/prepend/touch/cas and their *ByKey, setMulti/setMultiByKey, delete/deleteMulti and *ByKey, increment/decrement and *ByKey (also with initial value), getStats, getVersion, getServerByKey, checkKey, quit, resetServerList, flush, result codes and messages; binary and text protocol; server selection as in libmemcached (weighted and unweighted ketama, modula, md5/crc/fnv/murmur/one-at-a-time hashes); flags, payload and FastLZ and zlib compression byte-identical with PHP (450 values + 957 operations in 5 configurations, php/igbinary/json/json_array serializers); zstd and msgpack are not compiled into the reference PHP; getDelayed/fetch/fetchAll, getAllKeys, getLastError*, setEncodingKey, setBucket not done
- [x] FastLZ (fastlz.c from php-memcached) → `crates/php/memcached/src/fastlz.rs` — levels 1 and 2, output identical to C
- [~] `Redis` (phpredis) → `crates/php/redis/src/redis.rs` — connect (TCP, unix socket), auth, select, pipeline, mget, exists, unlink, del, scan, flushDb, info, set, setEx; other commands and TLS not done
