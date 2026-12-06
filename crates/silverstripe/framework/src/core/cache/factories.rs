//! The cache factories of `SilverStripe\Core\Cache`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use md5::{Digest, Md5};

use super::adapters::{ArrayCache, ChainCache, FilesystemCache, Psr16Pool};
use crate::php_serialize::PhpValue;
use super::CacheInterface;
use crate::core::environment::Environment;

/// the args of a cache service (the `constructor:` of its Injector definition), merged over the factory's
#[derive(Clone, Default, Debug, PartialEq)]
pub struct CacheArgs {
    /// `namespace`: the cache namespace.
    pub namespace: Option<String>,
    /// `defaultLifetime`: the lifetime (seconds) of items set without a TTL.
    pub default_lifetime: Option<i64>,
    /// `directory`: the filesystem cache directory.
    pub directory: Option<String>,
    /// `useInjector`: whether PHP creates the adapters through the Injector (carried along; unused by the Rust factories).
    pub use_injector: Option<bool>,
    /// `useInMemoryCache`: whether DefaultCacheFactory chains an in-memory cache in front (default true).
    pub use_in_memory_cache: Option<bool>,
    /// ApcuCacheFactory `version`
    pub version: Option<String>,
}

impl CacheArgs {
    /// array_merge($this->args, $args)
    pub fn merge(&self, over: &CacheArgs) -> CacheArgs {
        CacheArgs {
            namespace: over.namespace.clone().or_else(|| self.namespace.clone()),
            default_lifetime: over.default_lifetime.or(self.default_lifetime),
            directory: over.directory.clone().or_else(|| self.directory.clone()),
            use_injector: over.use_injector.or(self.use_injector),
            use_in_memory_cache: over.use_in_memory_cache.or(self.use_in_memory_cache),
            version: over.version.clone().or_else(|| self.version.clone()),
        }
    }
}

/// args with a namespace and a default lifetime, the common `constructor:` of cache.yml
pub fn cache_args(namespace: &str, default_lifetime: i64) -> CacheArgs {
    CacheArgs { namespace: Some(namespace.into()), default_lifetime: Some(default_lifetime), ..Default::default() }
}

/// SilverStripe\Core\Cache\CacheFactory
pub trait CacheFactory {
    /// create($service, $params): Err is the exception PHP throws
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String>;
}

/// SilverStripe\Core\Cache\InMemoryCacheFactory
pub trait InMemoryCacheFactory: CacheFactory {
    /// createPsr6()
    fn create_psr6(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String>;
}

/// the InMemoryCacheFactory named by SS_IN_MEMORY_CACHE_FACTORY
fn in_memory_factory(class: &str, base_path: &str) -> Option<Box<dyn InMemoryCacheFactory>> {
    match class.trim_start_matches('\\') {
        "SilverStripe\\Core\\Cache\\ApcuCacheFactory" => Some(Box::new(ApcuCacheFactory { base_path: base_path.into() })),
        "SilverStripe\\Core\\Cache\\MemcachedCacheFactory" => Some(Box::new(MemcachedCacheFactory { base_path: base_path.into() })),
        "SilverStripe\\Core\\Cache\\RedisCacheFactory" => Some(Box::new(RedisCacheFactory { base_path: base_path.into() })),
        _ => None,
    }
}

fn env(name: &str) -> Option<String> {
    Environment::get_env(name).map(|v| v.to_php_string()).filter(|v| !v.is_empty())
}

/// SilverStripe\Core\Cache\DefaultCacheFactory: a filesystem cache, chained behind an in-memory one when
/// SS_IN_MEMORY_CACHE_FACTORY names one
pub struct DefaultCacheFactory {
    /// The factory's own args (cache.yml), merged under the args of each service.
    pub args: CacheArgs,
    /// BASE_PATH, used for the default directory and the in-memory namespaces.
    pub base_path: String,
}

impl DefaultCacheFactory {
    /// the factory of cache.yml (`directory: TEMP_PATH`)
    pub fn new(base_path: &str) -> DefaultCacheFactory {
        let args = CacheArgs { directory: Some(super::temp_path(base_path)), ..Default::default() };
        DefaultCacheFactory { args, base_path: base_path.into() }
    }
}

impl CacheFactory for DefaultCacheFactory {
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        let args = self.args.merge(args);
        let namespace = args.namespace.clone().unwrap_or_default();
        let default_lifetime = args.default_lifetime.unwrap_or(0);
        let directory = args.directory.clone().unwrap_or_else(|| super::temp_path(&self.base_path));
        // In-memory caches are typically more resource constrained (number of items and storage space).
        let use_in_memory_cache = args.use_in_memory_cache.unwrap_or(true);
        // PhpFilesAdapter (opcache.enable_cli) stores the same items in PHP files: a filesystem pool here
        let filesystem_cache = FilesystemCache::new(&namespace, default_lifetime, &directory);
        let Some(class) = env("SS_IN_MEMORY_CACHE_FACTORY").filter(|_| use_in_memory_cache) else {
            return Ok(Box::new(filesystem_cache));
        };
        let factory = in_memory_factory(&class, &self.base_path)
            .ok_or("The value in your SS_IN_MEMORY_CACHE_FACTORY environment variable is not a valid InMemoryCacheFactory class name")?;
        // the cache lifetime is shorter there, to leave room for "hot cache" items
        let in_memory_args = CacheArgs { namespace: Some(namespace), default_lifetime: Some(default_lifetime / 5), use_injector: args.use_injector, ..Default::default() };
        let in_memory_cache = factory.create_psr6(service, &in_memory_args)?;
        Ok(Box::new(ChainCache::new(vec![in_memory_cache, Box::new(filesystem_cache)])))
    }
}

/// SilverStripe\Core\Cache\FilesystemCacheFactory
pub struct FilesystemCacheFactory {
    /// The directory the filesystem pools are created in.
    pub directory: String,
}

impl CacheFactory for FilesystemCacheFactory {
    fn create(&self, _service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        let namespace = args.namespace.clone().unwrap_or_default();
        Ok(Box::new(FilesystemCache::new(&namespace, args.default_lifetime.unwrap_or(0), &self.directory)))
    }
}

/// SilverStripe\Core\Cache\ManifestCacheFactory: SS_MANIFESTCACHE overrides the cache class
pub struct ManifestCacheFactory {
    /// The factory used when SS_MANIFESTCACHE is unset.
    pub inner: DefaultCacheFactory,
}

impl CacheFactory for ManifestCacheFactory {
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        let mut params = args.clone();
        params.use_injector = Some(false);
        let Some(class) = env("SS_MANIFESTCACHE") else {
            return self.inner.create(service, &params);
        };
        let class = class.trim_start_matches('\\');
        let base = &self.inner.base_path;
        match class {
            "SilverStripe\\Core\\Cache\\DefaultCacheFactory" => DefaultCacheFactory::new(base).create(service, &params),
            "SilverStripe\\Core\\Cache\\ManifestCacheFactory" => ManifestCacheFactory { inner: DefaultCacheFactory::new(base) }.create(service, &params),
            c => match in_memory_factory(c, base) {
                Some(f) => f.create(service, &params),
                None => {
                    let namespace = self.inner.args.merge(&params).namespace.unwrap_or_default();
                    match c {
                        "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter" | "Symfony\\Component\\Cache\\Psr16Cache" => Ok(Box::new(ArrayCache::new(0))),
                        "Symfony\\Component\\Cache\\Adapter\\FilesystemAdapter" | "Symfony\\Component\\Cache\\Adapter\\PhpFilesAdapter" => {
                            Ok(Box::new(FilesystemCache::new(&namespace, 0, &std::env::temp_dir().join("symfony-cache").to_string_lossy())))
                        }
                        _ => Err("SS_MANIFESTCACHE is not a valid CacheInterface, CacheItemPoolInterface or CacheFactory class name".into()),
                    }
                }
            },
        }
    }
}

/// `<namespace>_md5(BASE_PATH)`, the namespace of the in-memory pools
fn base_namespace(namespace: &Option<String>, base_path: &str) -> String {
    let hash: String = Md5::digest(base_path.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    match namespace {
        Some(ns) => format!("{ns}_{hash}"),
        None => hash,
    }
}

/// SilverStripe\Core\Cache\ApcuCacheFactory: APCu's shared memory is the server process here – one
/// in-memory pool per namespace (and version), shared by every cache created for it
pub struct ApcuCacheFactory {
    /// BASE_PATH, hashed into the pool namespace.
    pub base_path: String,
}

impl CacheFactory for ApcuCacheFactory {
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        self.create_psr6(service, args)
    }
}

impl InMemoryCacheFactory for ApcuCacheFactory {
    fn create_psr6(&self, _service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        static POOLS: OnceLock<Mutex<HashMap<String, Arc<ArrayCache>>>> = OnceLock::new();
        let namespace = base_namespace(&args.namespace, &self.base_path);
        // $version: when it changes, the pool's items are gone (ApcuAdapter clears the namespace)
        let version = args.version.clone().or_else(|| env("SS_APCU_VERSION")).unwrap_or_default();
        let lifetime = args.default_lifetime.unwrap_or(0);
        let mut pools = POOLS.get_or_init(Default::default).lock().unwrap();
        let pool = pools.entry(format!("{namespace}:{version}:{lifetime}")).or_insert_with(|| Arc::new(ArrayCache::new(lifetime)));
        Ok(Box::new(pool.clone()))
    }
}

/// SilverStripe\Core\Cache\MemcachedCacheFactory: needs SS_MEMCACHED_DSN and the memcached extension
pub struct MemcachedCacheFactory {
    /// BASE_PATH, hashed into the pool namespace.
    pub base_path: String,
}

impl CacheFactory for MemcachedCacheFactory {
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        self.create_psr6(service, args)
    }
}

impl InMemoryCacheFactory for MemcachedCacheFactory {
    fn create_psr6(&self, _service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        use symfony_cache::adapter::memcached_adapter::{self, ServerSpec};
        if !memcached_adapter::is_supported() {
            return Err("Memcached is not supported in the current environment. Cannot use Memcached cache.".into());
        }
        let dsn = env("SS_MEMCACHED_DSN").filter(|d| d != "0").ok_or("The SS_MEMCACHED_DSN environment variable must be set to use Memcached cache.")?;
        let namespace = base_namespace(&args.namespace, &self.base_path);
        let default_lifetime = args.default_lifetime.unwrap_or(0);
        let client = memcached_adapter::create_connection(&[ServerSpec::Dsn(dsn)], &[])?;
        let adapter = memcached_adapter::new::<PhpValue>(client, &namespace, default_lifetime)?;
        Ok(Box::new(Psr16Pool::new(adapter)))
    }
}

/// SilverStripe\Core\Cache\RedisCacheFactory: needs SS_REDIS_DSN and a redis client
pub struct RedisCacheFactory {
    /// BASE_PATH, hashed into the pool namespace.
    pub base_path: String,
}

impl CacheFactory for RedisCacheFactory {
    fn create(&self, service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        self.create_psr6(service, args)
    }
}

impl InMemoryCacheFactory for RedisCacheFactory {
    fn create_psr6(&self, _service: &str, args: &CacheArgs) -> Result<Box<dyn CacheInterface>, String> {
        use symfony_cache::adapter::redis_adapter;
        use symfony_cache::traits::redis_trait::{self, OptionValue};
        if !self.is_supported() {
            return Err("Redis is not supported in the current environment. Cannot use Redis cache.".into());
        }
        let dsn = env("SS_REDIS_DSN").filter(|d| d != "0").ok_or("The SS_REDIS_DSN environment variable must be set to use Redis cache.")?;
        let namespace = base_namespace(&args.namespace, &self.base_path);
        let default_lifetime = args.default_lifetime.unwrap_or(0);
        let client = redis_trait::create_connection(&dsn, &[("lazy".into(), OptionValue::Bool(true))])?;
        let adapter = redis_adapter::new::<PhpValue>(client, &namespace, default_lifetime)?;
        Ok(Box::new(Psr16Pool::new(adapter)))
    }
}

impl RedisCacheFactory {
    /// isSupported(): this port's \Redis client (php-redis) stands for the "redis" extension
    pub fn is_supported(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> String {
        std::env::temp_dir().join(format!("ss-rust-cache-test-{name}-{}", std::process::id())).to_string_lossy().into_owned()
    }

    #[test]
    fn array_cache_ttl_and_default() {
        let c = ArrayCache::new(0);
        assert!(c.set("a", PhpValue::str("x"), None));
        assert_eq!(c.get("a", PhpValue::Null), PhpValue::str("x"));
        assert!(c.has("a"));
        c.set("a", PhpValue::str("y"), Some(0));
        assert!(!c.has("a"));
        assert_eq!(c.get("b", PhpValue::Int(5)), PhpValue::Int(5));
    }

    #[test]
    fn filesystem_cache_roundtrip_and_clear() {
        let c = FilesystemCache::new("ns", 0, &dir("fs"));
        assert!(c.set("key", PhpValue::Int(3), None));
        assert_eq!(c.get("key", PhpValue::Null), PhpValue::Int(3));
        let c2 = FilesystemCache::new("ns", 0, &dir("fs"));
        assert!(c2.has("key"));
        assert!(c2.delete("key"));
        assert!(!c.has("key"));
        c.set("k2", PhpValue::Bool(true), None);
        assert!(c.clear());
        assert!(!c.has("k2"));
    }

    #[test]
    fn chain_cache_syncs_back() {
        let fast = Arc::new(ArrayCache::new(0));
        let slow = Arc::new(ArrayCache::new(0));
        slow.set("k", PhpValue::str("v"), None);
        let chain = ChainCache::new(vec![Box::new(fast.clone()), Box::new(slow.clone())]);
        assert_eq!(chain.get("k", PhpValue::Null), PhpValue::str("v"));
        assert!(fast.has("k"));
    }

    #[test]
    fn default_factory_and_apcu_sharing() {
        let f = DefaultCacheFactory { args: CacheArgs { directory: Some(dir("df")), ..Default::default() }, base_path: "/base".into() };
        let c = f.create("svc", &cache_args("cacheblock", 600)).unwrap();
        c.set("x", PhpValue::Int(1), None);
        assert_eq!(c.get("x", PhpValue::Null), PhpValue::Int(1));
        c.clear();
        let apcu = ApcuCacheFactory { base_path: "/base".into() };
        let a = apcu.create("s", &cache_args("ns", 0)).unwrap();
        let b = apcu.create("s", &cache_args("ns", 0)).unwrap();
        a.set("shared", PhpValue::Int(2), None);
        assert_eq!(b.get("shared", PhpValue::Null), PhpValue::Int(2));
        Environment::set_env("SS_MEMCACHED_DSN", PhpValue::str(""));
        let err = MemcachedCacheFactory { base_path: "/base".into() }.create("s", &CacheArgs::default()).err();
        assert_eq!(err.as_deref(), Some("The SS_MEMCACHED_DSN environment variable must be set to use Memcached cache."));
    }

    #[test]
    fn key_validation() {
        assert!(super::super::validate_key("ok_key.1").is_ok());
        assert!(super::super::validate_key("bad/key").is_err());
        assert!(super::super::validate_key("").is_err());
    }
}

/// MemcachedCacheFactory and RedisCacheFactory against PHP's Symfony MemcachedAdapter / RedisAdapter
/// (Predis) on the fake servers of tools/fake-servers: what one writes the other reads, and a clear()
/// is seen by both.
/// SS_PHP=<ss-php> PHP_BIN="<php>|<args>" PREDIS_AUTOLOAD=<predis vendor/autoload.php> cargo test -- --ignored interop
#[cfg(test)]
mod interop {
    use super::*;
    use std::process::{Child, Command, Stdio};

    fn tools() -> String {
        format!("{}/../../../tools/fake-servers", env!("CARGO_MANIFEST_DIR"))
    }

    fn php(args: &[&str]) -> serde_json::Value {
        let bin = std::env::var("PHP_BIN").unwrap_or_else(|_| "php".into());
        let mut cmd: Vec<String> = bin.split('|').map(String::from).collect();
        cmd.push(format!("{}/cache-interop.php", tools()));
        cmd.extend(args.iter().map(|s| s.to_string()));
        let out = Command::new(&cmd[0]).args(&cmd[1..]).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("php: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    fn server(script: &str, port: &str) -> Child {
        server_with(script, &[port])
    }

    fn server_with(script: &str, args: &[&str]) -> Child {
        let mut server = Command::new("python3").arg(format!("{}/{script}", tools())).args(args).stdout(Stdio::piped()).spawn().unwrap();
        use std::io::BufRead;
        let mut line = String::new();
        std::io::BufReader::new(server.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        server
    }

    /// the exchange between PHP and Rust on one pool
    fn exchange(cache: &dyn CacheInterface, kind: &str, dsn: &str, ns: &str) -> Vec<String> {
        // PHP writes, Rust reads
        let written = php(&[kind, "write", dsn, ns]);
        let mut diffs = vec![];
        for (k, ser) in written.as_object().unwrap() {
            let got = cache.get(k, PhpValue::str("MISS")).to_serialized();
            let want = crate::php_serialize::unserialize(ser.as_str().unwrap()).unwrap().to_serialized();
            if got != want {
                diffs.push(format!("{k}: {got} vs {want}"));
            }
        }
        assert!(!cache.has("php_expired"));

        // Rust writes, PHP reads
        let values = [
            ("rs_str", PhpValue::str("hello ñüøç")),
            ("rs_int", PhpValue::Int(-7)),
            ("rs_bool", PhpValue::Bool(true)),
            ("rs_false", PhpValue::Bool(false)),
            ("rs_null", PhpValue::Null),
            ("rs_big", PhpValue::str("rust ".repeat(3000))),
            ("rs_arr", crate::php_serialize::unserialize("a:2:{s:1:\"a\";i:1;i:5;a:1:{i:0;b:1;}}").unwrap()),
        ];
        for (k, v) in &values {
            assert!(cache.set(k, v.clone(), None), "set {k}");
        }
        let long = format!("rs_long_{}", "y".repeat(300));
        assert!(cache.set(&long, PhpValue::str("long"), Some(100)));
        let mut keys: Vec<&str> = values.iter().map(|(k, _)| *k).collect();
        keys.push(&long);
        keys.push("rs_missing");
        let mut args = vec![kind, "read", dsn, ns];
        args.extend(keys.iter());
        let read = php(&args);
        for (k, v) in &values {
            let got = read[*k].as_str().map(|s| crate::php_serialize::unserialize(s).unwrap().to_serialized());
            if got.as_deref() != Some(v.to_serialized().as_str()) {
                diffs.push(format!("{k}: php read {got:?}"));
            }
        }
        assert_eq!(read[long.as_str()].as_str(), Some("s:4:\"long\";"));
        assert!(read["rs_missing"].is_null());
        assert!(cache.delete("rs_str"));
        assert!(php(&[kind, "read", dsn, ns, "rs_str"])["rs_str"].is_null());

        // a clear() in Rust is seen by PHP, and the other way round
        assert!(cache.clear());
        assert!(php(&[kind, "read", dsn, ns, "rs_int"])["rs_int"].is_null());
        cache.set("after", PhpValue::Int(1), None);
        assert_eq!(php(&[kind, "read", dsn, ns, "after"])["after"].as_str(), Some("i:1;"));
        assert_eq!(php(&[kind, "clear", dsn, ns]), serde_json::Value::Bool(true));
        cache.reset();
        assert!(!cache.has("after"));
        diffs
    }

    #[test]
    #[ignore]
    fn memcached_interop() {
        let mut server = server("memcached.py", "21299");
        let dsn = "memcached://127.0.0.1:21299";
        Environment::set_env("SS_MEMCACHED_DSN", PhpValue::str(dsn));
        let cache = MemcachedCacheFactory { base_path: "/var/www/site".into() }.create("svc", &cache_args("interop", 0)).unwrap();
        let ns = base_namespace(&Some("interop".into()), "/var/www/site");
        let diffs = exchange(cache.as_ref(), "memcached", dsn, &ns);
        let _ = server.kill();
        assert!(diffs.is_empty(), "{diffs:#?}");
    }

    #[test]
    #[ignore]
    fn redis_interop() {
        let mut server = server("redis.py", "21298");
        let dsn = "redis://127.0.0.1:21298/3";
        Environment::set_env("SS_REDIS_DSN", PhpValue::str(dsn));
        let cache = RedisCacheFactory { base_path: "/var/www/site".into() }.create("svc", &cache_args("interop", 0)).unwrap();
        let ns = base_namespace(&Some("interop".into()), "/var/www/site");
        let diffs = exchange(cache.as_ref(), "redis", dsn, &ns);
        let _ = server.kill();
        assert!(diffs.is_empty(), "{diffs:#?}");
    }

    /// the exchange over a Redis DSN on fake servers started with `args`
    fn redis_exchange(args: &[&str], dsn: &str) -> Vec<String> {
        let mut server = server_with("redis.py", args);
        Environment::set_env("SS_REDIS_DSN", PhpValue::str(dsn));
        let cache = RedisCacheFactory { base_path: "/var/www/site".into() }.create("svc", &cache_args("interop", 0)).unwrap();
        let ns = base_namespace(&Some("interop".into()), "/var/www/site");
        let diffs = exchange(cache.as_ref(), "redis", dsn, &ns);
        let _ = server.kill();
        diffs
    }

    /// \RedisCluster against Predis' cluster connection: the keys in the slots of three masters
    #[test]
    #[ignore]
    fn redis_cluster_interop() {
        let diffs = redis_exchange(&["21290,21291,21292", "--cluster"], "redis:?host[127.0.0.1:21290]&host[127.0.0.1:21291]&redis_cluster=1");
        assert!(diffs.is_empty(), "{diffs:#?}");
    }

    /// the master a Sentinel names, against Predis' sentinel replication
    #[test]
    #[ignore]
    fn redis_sentinel_interop() {
        let mut data = server("redis.py", "21293");
        let diffs = redis_exchange(&["21294", "--sentinel", "mymaster", "127.0.0.1:21293"], "redis://127.0.0.1:21294/2?redis_sentinel=mymaster");
        let _ = data.kill();
        assert!(diffs.is_empty(), "{diffs:#?}");
    }

    /// rediss:// with the CA of the test certificate
    #[test]
    #[ignore]
    fn redis_tls_interop() {
        let tls = format!("{}/tls", tools());
        let dsn = format!("rediss://127.0.0.1:21295/1?ssl[cafile]={tls}/ca.pem");
        let diffs = redis_exchange(&["21295", "--tls", &format!("{tls}/server.pem"), &format!("{tls}/server.key")], &dsn);
        assert!(diffs.is_empty(), "{diffs:#?}");
    }

    /// \RedisArray (Predis shards differently, so no PHP here): every key on the node
    /// `crc32($key) * 3 / 0xffffffff` (computed by PHP), and clear() over all nodes
    #[test]
    #[ignore]
    fn redis_array_distribution() {
        let mut server = server_with("redis.py", &["21286,21287,21288"]);
        let dsn = "redis:?host[127.0.0.1:21286]&host[127.0.0.1:21287]&host[127.0.0.1:21288]";
        Environment::set_env("SS_REDIS_DSN", PhpValue::str(dsn));
        let cache = RedisCacheFactory { base_path: "/var/www/site".into() }.create("svc", &cache_args("array", 0)).unwrap();
        for i in 0..60 {
            assert!(cache.set(&format!("k{i}"), PhpValue::Int(i), None));
        }
        for i in 0..60 {
            assert_eq!(cache.get(&format!("k{i}"), PhpValue::Null), PhpValue::Int(i));
        }
        // the ids on each node
        let mut on_node: Vec<(String, usize)> = vec![];
        for (n, port) in [21286u16, 21287, 21288].iter().enumerate() {
            let mut r = php_redis::Redis::new();
            r.connect("127.0.0.1", *port, 1.0, 0.0, None).unwrap();
            let mut cursor = None;
            while let Some(keys) = r.scan(&mut cursor, "*", 1000).unwrap() {
                on_node.extend(keys.into_iter().map(|k| (k, n)));
                if cursor.as_deref() == Some("0") {
                    break;
                }
            }
        }
        assert!(on_node.len() >= 60);
        let script = format!("foreach ({} as $k) echo intdiv(crc32($k) * 3, 0xffffffff), \"\\n\";", serde_json::to_string(&on_node.iter().map(|(k, _)| k).collect::<Vec<_>>()).unwrap().replace('[', "[").replace(']', "]"));
        let bin = std::env::var("PHP_BIN").unwrap_or_else(|_| "php".into());
        let mut cmd: Vec<String> = bin.split('|').map(String::from).collect();
        cmd.extend(["-r".into(), script]);
        let out = Command::new(&cmd[0]).args(&cmd[1..]).output().unwrap();
        let want: Vec<usize> = String::from_utf8_lossy(&out.stdout).lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(on_node.iter().map(|(_, n)| *n).collect::<Vec<_>>(), want);
        assert!((0..3).all(|n| on_node.iter().any(|(_, m)| *m == n)), "all nodes used");
        assert!(cache.clear());
        cache.reset();
        assert_eq!(cache.get("k1", PhpValue::Null), PhpValue::Null);
        let _ = server.kill();
    }
}
