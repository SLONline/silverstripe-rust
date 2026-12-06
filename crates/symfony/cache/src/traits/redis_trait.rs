//! `Symfony\Component\Cache\Traits\RedisTrait` with the phpredis clients (crate php-redis), as with the
//! "redis" extension loaded: createConnection() of a DSN to one node (\Redis over TCP, TLS or a Unix
//! socket, auth, dbindex, timeouts, lazy; its master from Sentinel), to several (\RedisArray) or to a
//! Redis Cluster (\RedisCluster), and the storage of RedisAdapter over each. Relay and Predis are not
//! ported: a `class` of theirs fails as a class that does not exist.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

use php_redis::redis::{Auth, Redis, Reply};
use php_redis::redis_array::{RedisArray, RedisArrayOptions};
use php_redis::redis_cluster::{self, ClusterOptions, RedisCluster};
use php_redis::redis_sentinel::{RedisSentinel, SentinelOptions};
use php_redis::tls::SslOptions;

use crate::adapter::abstract_adapter::{AbstractAdapter, Backend, SaveResult};
use crate::marshaller::default_marshaller::{CacheValue, DefaultMarshaller};
use crate::php_functions::{filter_bool, parse_query, parse_query_array, parse_url, rawurldecode};

/// the master a Sentinel names (the sentinel part of the initializer)
#[derive(Clone, Debug, PartialEq)]
pub struct SentinelParams {
    /// `$params['sentinel']`: the name of the master
    pub master: String,
    /// the sentinels: host (tls:// prefixed with TLS) and port
    pub hosts: Vec<(String, u16)>,
    /// the auth of the sentinels (`$sentinelAuth`)
    pub auth: Option<Auth>,
}

/// the parameters the connection is made with (the initializer of createConnection())
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectParams {
    /// The host (or the Unix socket path; `tls://` prefixed with TLS).
    pub host: String,
    /// The port.
    pub port: u16,
    /// The connection timeout in seconds.
    pub timeout: f64,
    /// The read timeout in seconds.
    pub read_timeout: f64,
    /// The TCP keepalive in seconds (`0`: not set).
    pub tcp_keepalive: i64,
    /// The database index selected after connecting.
    pub dbindex: i64,
    /// The credentials, if any.
    pub auth: Option<Auth>,
    /// `'stream' => filterSslOptions($params['ssl'])`
    pub ssl: Option<SslOptions>,
    /// The Sentinel to ask for the master, if any.
    pub sentinel: Option<SentinelParams>,
}

/// the \Redis of createConnection(): connected on first use when `lazy` (RedisProxy)
pub struct LazyRedis {
    /// The connection parameters.
    pub params: ConnectParams,
    redis: Option<Redis>,
}

impl LazyRedis {
    /// the initializer: Err is its InvalidArgumentException
    fn initialize(p: &ConnectParams) -> Result<Redis, String> {
        let (mut host, mut port) = (p.host.clone(), p.port);
        if let Some(s) = &p.sentinel {
            let mut address = None;
            for (h, sp) in &s.hosts {
                let mut sentinel = RedisSentinel::new(SentinelOptions {
                    host: h.clone(),
                    port: *sp,
                    connect_timeout: p.timeout,
                    read_timeout: p.read_timeout,
                    auth: s.auth.clone(),
                    ssl: p.ssl.clone(),
                });
                // a sentinel that fails is skipped (the RedisException is caught)
                if let Ok(Some(a)) = sentinel.get_master_addr_by_name(&s.master) {
                    address = Some(a);
                    break;
                }
            }
            let Some((h, sp)) = address else {
                return Err(format!("Failed to retrieve master information from sentinel \"{}\".", s.master));
            };
            host = h;
            // (int) of the port string connect() takes
            port = sp.trim().parse().unwrap_or(0);
        }
        let mut redis = Redis::new();
        redis.connect_with(&host, port, p.timeout, p.read_timeout, p.auth.as_ref(), p.ssl.as_ref()).map_err(|e| format!("Redis connection failed: {e}"))?;
        if 0 < p.tcp_keepalive {
            redis.set_option(php_redis::redis::OPT_TCP_KEEPALIVE, &p.tcp_keepalive.to_string());
        }
        if !redis.select(p.dbindex).map_err(|e| format!("Redis connection failed: {e}"))? {
            let e = redis.get_last_error().unwrap_or_default();
            return Err(format!("Redis connection failed: {}.", e.strip_prefix("ERR ").unwrap_or(&e)));
        }
        Ok(redis)
    }

    /// the client, connecting it the first time
    pub fn get(&mut self) -> Result<&mut Redis, String> {
        if self.redis.is_none() {
            self.redis = Some(Self::initialize(&self.params)?);
        }
        Ok(self.redis.as_mut().unwrap())
    }
}

/// the parameters of the \RedisCluster initializer
#[derive(Clone, Debug)]
pub struct ClusterParams {
    /// The seed nodes (`host:port`).
    pub seeds: Vec<String>,
    /// The cluster options (timeouts, auth, TLS).
    pub options: ClusterOptions,
    /// The TCP keepalive in seconds (`0`: not set).
    pub tcp_keepalive: i64,
    /// RedisCluster::OPT_SLAVE_FAILOVER of `$params['failover']`
    pub failover: i64,
}

/// the \RedisCluster of createConnection(): made on first use when `lazy` (RedisClusterProxy)
pub struct LazyCluster {
    /// The parameters of the cluster.
    pub params: ClusterParams,
    cluster: Option<RedisCluster>,
}

impl LazyCluster {
    fn initialize(p: &ClusterParams) -> Result<RedisCluster, String> {
        let mut c = RedisCluster::new(&p.seeds, p.options.clone()).map_err(|e| format!("Redis connection failed: {e}"))?;
        if 0 < p.tcp_keepalive {
            c.set_option(php_redis::redis::OPT_TCP_KEEPALIVE, &p.tcp_keepalive.to_string());
        }
        c.set_option(redis_cluster::OPT_SLAVE_FAILOVER, &p.failover.to_string());
        Ok(c)
    }

    /// the client, made the first time
    pub fn get(&mut self) -> Result<&mut RedisCluster, String> {
        if self.cluster.is_none() {
            self.cluster = Some(Self::initialize(&self.params)?);
        }
        Ok(self.cluster.as_mut().unwrap())
    }
}

/// what createConnection() returns
pub enum RedisClient {
    /// One node (\Redis).
    Redis(LazyRedis),
    /// Several nodes (\RedisArray).
    Array(RedisArray),
    /// A Redis Cluster (\RedisCluster).
    Cluster(LazyCluster),
}

impl RedisClient {
    /// the parameters of a \Redis (None for an array or a cluster)
    pub fn params(&self) -> Option<&ConnectParams> {
        match self {
            RedisClient::Redis(r) => Some(&r.params),
            _ => None,
        }
    }
}

/// an option of createConnection()
#[derive(Clone, Debug, PartialEq)]
pub enum OptionValue {
    /// A string option.
    Str(String),
    /// A bool option.
    Bool(bool),
    /// An int option.
    Int(i64),
    /// `[$user, $password]` (the `auth` option)
    Acl(String, String),
    /// the `ssl` option: the stream context options
    Ssl(SslOptions),
}

impl OptionValue {
    fn as_string(&self) -> String {
        match self {
            OptionValue::Str(s) => s.clone(),
            OptionValue::Int(i) => i.to_string(),
            OptionValue::Bool(b) => if *b { "1".into() } else { String::new() },
            OptionValue::Acl(..) | OptionValue::Ssl(_) => "Array".into(),
        }
    }
    /// (float)
    fn as_float(&self) -> f64 {
        match self {
            OptionValue::Int(i) => *i as f64,
            OptionValue::Bool(b) => *b as i64 as f64,
            OptionValue::Acl(..) | OptionValue::Ssl(_) => 1.0,
            OptionValue::Str(s) => {
                let t = s.trim_start();
                let end = (1..=t.len()).rev().find(|&i| t.is_char_boundary(i) && t[..i].parse::<f64>().is_ok()).unwrap_or(0);
                t[..end].parse().unwrap_or(0.0)
            }
        }
    }
}

/// createConnection($dsn, $options): Err is the exception
pub fn create_connection(dsn: &str, options: &[(String, OptionValue)]) -> Result<RedisClient, String> {
    let scheme = match () {
        _ if dsn.starts_with("redis:") => "redis",
        _ if dsn.starts_with("rediss:") => "rediss",
        _ if dsn.starts_with("valkey:") => "valkey",
        _ if dsn.starts_with("valkeys:") => "valkeys",
        _ => return Err("Invalid Redis DSN: it does not start with \"redis[s]:\" nor \"valkey[s]:\".".into()),
    };

    // '#^'.$scheme.':(//)?(?:(?:(?<user>[^:@]*+):)?(?<password>[^@]*+)@)?#'
    let rest = &dsn[scheme.len() + 1..];
    let (slashes, rest) = match rest.strip_prefix("//") {
        Some(r) => ("//", r),
        None => ("", rest),
    };
    let mut auth: Option<Auth> = None;
    let rest = match rest.find('@') {
        Some(at) => {
            let userinfo = &rest[..at];
            let (user, password) = match userinfo.split_once(':') {
                Some((u, p)) if !u.contains('@') => (u, p),
                _ => ("", userinfo),
            };
            auth = if user.is_empty() || user == "default" {
                let p = rawurldecode(password);
                (!p.is_empty()).then_some(Auth::Password(p))
            } else {
                Some(Auth::Acl(rawurldecode(user), rawurldecode(password)))
            };
            &rest[at + 1..]
        }
        None => rest,
    };
    let (host, port, path, query_str) = parse_url(&format!("file:{slashes}{rest}")).map_err(|_| "Invalid Redis DSN.".to_string())?;
    let tls = scheme == "rediss" || scheme == "valkeys";

    let mut query: Vec<(String, String)> = vec![];
    let mut hosts: Vec<(Option<String>, u16, Option<String>)> = vec![];
    if let Some(q) = &query_str {
        let (plain, query_hosts) = parse_query(q);
        if plain.iter().any(|(k, _)| k == "host") {
            return Err("Invalid Redis DSN: query parameter \"host\" must be an array.".into());
        }
        for (h, _parameters) in query_hosts.unwrap_or_default() {
            match h.rfind(':') {
                None => hosts.push((Some(h.clone()), 6379, None)),
                Some(i) => match h[i + 1..].trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u16>() {
                    Ok(p) if p != 0 => hosts.push((Some(h[..i].to_string()), p, None)),
                    _ => hosts.push((None, 0, Some(h[..i].to_string()))),
                },
            }
        }
        query = plain;
    }
    let q = |name: &str| query.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());

    let mut dbindex: Option<String> = None;
    if host.is_some() || path.is_some() {
        let mut path = path.clone();
        if let Some(p) = &path {
            // #/(\d+)?$#
            let digits: String = p.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
            if p[..p.len() - digits.len()].ends_with('/') {
                dbindex = Some(if digits.is_empty() { q("dbindex").unwrap_or_else(|| "0".into()) } else { digits.clone() });
                path = Some(p[..p.len() - digits.len() - 1].to_string());
            } else if host.is_some() {
                return Err("Invalid Redis DSN: parameter \"dbindex\" must be a number.".into());
            }
        }
        match &host {
            Some(h) => hosts.insert(0, (Some(h.clone()), port.unwrap_or(6379), None)),
            None => hosts.insert(0, (None, 0, path)),
        }
    }
    if hosts.is_empty() {
        return Err("Invalid Redis DSN: missing host.".into());
    }
    if let (Some(d), Some(qd)) = (&dbindex, q("dbindex")) {
        if *d != qd {
            return Err("Invalid Redis DSN: path and query \"dbindex\" parameters mismatch.".into());
        }
    }

    // $params += $query + $options + self::$defaultConnectionOptions
    let param = |name: &str| -> Option<OptionValue> {
        if name == "dbindex" {
            if let Some(d) = &dbindex {
                return Some(OptionValue::Str(d.clone()));
            }
        }
        q(name).map(OptionValue::Str).or_else(|| options.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
    };
    let alias = |key: &str, alias: &str| q(key).or_else(|| q(alias)).map(OptionValue::Str).or_else(|| {
        options.iter().find(|(k, _)| k == key).or_else(|| options.iter().find(|(k, _)| k == alias)).map(|(_, v)| v.clone())
    });
    let sentinel = alias("sentinel", "sentinel_master").or_else(|| alias("sentinel", "redis_sentinel"));
    let cluster = alias("cluster", "redis_cluster");

    // $params['ssl']: the query's ssl[…], else the option's; the boolean ones filtered
    let mut ssl: Option<SslOptions> = parse_query_array(query_str.as_deref().unwrap_or(""), "ssl").or_else(|| {
        options.iter().find(|(k, _)| k == "ssl").map(|(_, v)| match v {
            OptionValue::Ssl(o) => o.clone(),
            _ => vec![],
        })
    });
    if let Some(o) = ssl.as_mut() {
        for (name, value) in o.iter_mut() {
            if BOOLEAN_STREAM_OPTIONS.contains(&name.as_str()) {
                *value = match filter_bool(value) {
                    Some(b) => if b { "1".into() } else { String::new() },
                    None => return Err(format!("Invalid Redis DSN: parameter \"ssl[{name}]\" must be a boolean.")),
                };
            }
        }
    }

    let auth_param = param("auth").map(|a| match a {
        OptionValue::Acl(u, p) => Auth::Acl(u, p),
        a => Auth::Password(a.as_string()),
    });
    let (auth, sentinel_auth) = match &sentinel {
        None => (auth_param.or(auth), None),
        Some(_) => (auth.or_else(|| auth_param.clone()), auth_param),
    };

    let bool_param = |name: &str, v: Option<OptionValue>| -> Result<bool, String> {
        match v {
            None => Ok(false),
            Some(OptionValue::Bool(b)) => Ok(b),
            Some(v) => filter_bool(&v.as_string()).ok_or_else(|| format!("Invalid Redis DSN: parameter \"{name}\" must be a boolean.")),
        }
    };
    // `lazy` is null unless given
    let lazy = match param("lazy") {
        None => None,
        v => Some(bool_param("lazy", v)?),
    };
    let _persistent = bool_param("persistent", param("persistent"))?;
    let cluster = bool_param("cluster", cluster)?;
    let sentinel = sentinel.map(|s| s.as_string());
    if cluster && sentinel.is_some() {
        return Err("Cannot use both \"cluster\" and \"sentinel\" at the same time.".into());
    }

    let class = match param("class") {
        Some(c) => c.as_string().trim_start_matches('\\').to_string(),
        None if cluster => "RedisCluster".into(),
        None if sentinel.is_none() && 1 < hosts.len() => "RedisArray".into(),
        None => "Redis".into(),
    };
    let timeout = param("timeout").map(|v| v.as_float()).unwrap_or(30.0);
    let read_timeout = param("read_timeout").map(|v| v.as_float()).unwrap_or(0.0);
    let tcp_keepalive = param("tcp_keepalive").map(|v| v.as_float() as i64).unwrap_or(0);
    // "tcp" hosts as "host:port", "tls" ones prefixed, unix sockets as the path
    let host_strings = || -> Vec<String> {
        hosts
            .iter()
            .map(|(h, p, path)| match h {
                Some(h) if tls => format!("tls://{h}:{p}"),
                Some(h) => format!("{h}:{p}"),
                None => path.clone().unwrap_or_default(),
            })
            .collect()
    };

    match class.as_str() {
        "Redis" => {
            let tls_host = |h: &str| if tls { format!("tls://{h}") } else { h.to_string() };
            let (h, p, unix_path) = hosts[0].clone();
            let (host, port) = match (h, unix_path) {
                (Some(h), _) => (tls_host(&h), p),
                (None, path) => (path.unwrap_or_default(), 0),
            };
            let sentinel = sentinel.map(|master| SentinelParams {
                master,
                hosts: hosts.iter().map(|(h, p, path)| match h {
                    Some(h) => (tls_host(h), *p),
                    None => (path.clone().unwrap_or_default(), 0),
                }).collect(),
                auth: sentinel_auth,
            });
            let params = ConnectParams {
                host,
                port,
                timeout,
                read_timeout,
                tcp_keepalive,
                dbindex: param("dbindex").map(|v| v.as_float() as i64).unwrap_or(0),
                auth,
                ssl: ssl.filter(|o| !o.is_empty()),
                sentinel,
            };
            let mut redis = LazyRedis { params, redis: None };
            if !lazy.unwrap_or(false) {
                redis.get()?;
            }
            Ok(RedisClient::Redis(redis))
        }
        "RedisArray" => {
            if sentinel.is_some() {
                return Err(format!("Cannot use Redis Sentinel: class \"{class}\" does not extend \"Predis\\Client\" and neither ext-redis >= 5.2 nor ext-relay have been found."));
            }
            let options = RedisArrayOptions {
                connect_timeout: timeout,
                read_timeout,
                auth,
                lazy_connect: lazy.unwrap_or(true),
                consistent: param("consistent").is_some_and(|v| match v {
                    OptionValue::Bool(b) => b,
                    v => { let s = v.as_string(); !s.is_empty() && s != "0" }
                }),
            };
            let mut array = RedisArray::new(host_strings(), options).map_err(|e| format!("Redis connection failed: {e}"))?;
            if 0 < tcp_keepalive {
                array.set_option(php_redis::redis::OPT_TCP_KEEPALIVE, &tcp_keepalive.to_string());
            }
            Ok(RedisClient::Array(array))
        }
        "RedisCluster" => {
            if sentinel.is_some() {
                return Err(format!("Cannot use Redis Sentinel: class \"{class}\" does not extend \"Predis\\Client\" and neither ext-redis >= 5.2 nor ext-relay have been found."));
            }
            let failover = match param("failover").map(|v| v.as_string()).as_deref().unwrap_or("none") {
                "error" => redis_cluster::FAILOVER_ERROR,
                "distribute" => redis_cluster::FAILOVER_DISTRIBUTE,
                "slaves" => redis_cluster::FAILOVER_DISTRIBUTE_SLAVES,
                "none" => redis_cluster::FAILOVER_NONE,
                f => return Err(format!("Unhandled match case '{f}'")),
            };
            let params = ClusterParams {
                seeds: host_strings(),
                options: ClusterOptions { timeout, read_timeout, auth, ssl },
                tcp_keepalive,
                failover,
            };
            let mut cluster = LazyCluster { params, cluster: None };
            if !lazy.unwrap_or(false) {
                cluster.get()?;
            }
            Ok(RedisClient::Cluster(cluster))
        }
        "Predis\\Client" | "Relay\\Relay" | "Relay\\Cluster" => Err(format!("Class \"{class}\" does not exist.")),
        c => Err(format!("Class \"{c}\" does not exist.")),
    }
}

/// $booleanStreamOptions
const BOOLEAN_STREAM_OPTIONS: [&str; 7] = ["allow_self_signed", "capture_peer_cert", "capture_peer_cert_chain", "disable_compression", "SNI_enabled", "verify_peer", "verify_peer_name"];

/// The storage of RedisAdapter: the client of createConnection() and the marshaller.
pub struct RedisBackend<V> {
    redis: RedisClient,
    marshaller: DefaultMarshaller,
    _v: PhantomData<V>,
}

/// init($redis, $namespace, $defaultLifetime)
pub fn init<V: CacheValue>(redis: RedisClient, namespace: &str, default_lifetime: i64) -> Result<AbstractAdapter<RedisBackend<V>>, String> {
    let backend = RedisBackend { redis, marshaller: DefaultMarshaller::new(), _v: PhantomData };
    let adapter = AbstractAdapter::new(backend, namespace, default_lifetime, None)?;
    if let Some(c) = namespace.chars().find(|c| !(c.is_ascii_alphanumeric() || "-+_.".contains(*c))) {
        return Err(format!("RedisAdapter namespace contains \"{c}\" but only characters in [-+_.A-Za-z0-9] are allowed."));
    }
    Ok(adapter)
}

/// `static $unlink = true;` of doDelete()
static UNLINK: AtomicBool = AtomicBool::new(true);

/// a truthy PHP string (not "" nor "0")
fn truthy(v: &[u8]) -> bool {
    !v.is_empty() && v != b"0"
}

/// addcslashes($s, '*?[]\\')
fn addcslashes(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "*?[]\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// a host of getHosts(): the \Redis, an instance of the RedisArray, a master of the cluster
#[derive(Clone)]
enum Host {
    Single,
    ArrayNode(usize),
    ClusterNode((String, u16)),
}

impl<V: CacheValue> RedisBackend<V> {
    /// the \Redis (None for a RedisArray or a RedisCluster)
    pub fn redis(&mut self) -> Result<&mut Redis, String> {
        match &mut self.redis {
            RedisClient::Redis(r) => r.get(),
            _ => Err("not a \\Redis".into()),
        }
    }

    /// getHosts()
    fn hosts(&mut self) -> Result<Vec<Host>, String> {
        Ok(match &mut self.redis {
            RedisClient::Redis(_) => vec![Host::Single],
            RedisClient::Array(a) => (0..a.hosts().len()).map(Host::ArrayNode).collect(),
            RedisClient::Cluster(c) => c.get()?.masters().into_iter().map(Host::ClusterNode).collect(),
        })
    }

    /// the \Redis connection of a host
    fn host(&mut self, h: &Host) -> Result<&mut Redis, String> {
        match (&mut self.redis, h) {
            (RedisClient::Redis(r), _) => r.get(),
            (RedisClient::Array(a), Host::ArrayNode(i)) => a.node(*i),
            (RedisClient::Cluster(c), Host::ClusterNode(n)) => c.get()?.master_redis(n),
            _ => Err("unknown host".into()),
        }
    }

    /// $host->getOption(\Redis::OPT_PREFIX)
    fn host_prefix(&mut self, h: &Host) -> Result<String, String> {
        Ok(match &mut self.redis {
            RedisClient::Cluster(c) => c.get()?.get_option(php_redis::redis::OPT_PREFIX),
            _ => self.host(h)?.get_option(php_redis::redis::OPT_PREFIX),
        }
        .unwrap_or_default())
    }
}

impl<V: CacheValue> Backend for RedisBackend<V> {
    type Value = V;

    fn do_fetch(&mut self, ids: &[String]) -> Result<Vec<(String, V)>, String> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let values = match &mut self.redis {
            RedisClient::Redis(r) => r.get()?.mget(ids)?,
            RedisClient::Array(a) => a.mget(ids)?,
            RedisClient::Cluster(c) => c.get()?.mget(ids)?,
        };
        let Some(values) = values.filter(|v| v.len() == ids.len()) else {
            return Ok(vec![]);
        };
        // array_combine($ids, $values): a later duplicate id wins, at the first one's place
        let mut combined: Vec<(String, Option<Vec<u8>>)> = vec![];
        for (id, v) in ids.iter().zip(values) {
            match combined.iter_mut().find(|(i, _)| i == id) {
                Some(e) => e.1 = v,
                None => combined.push((id.clone(), v)),
            }
        }
        let mut result = vec![];
        for (id, v) in combined {
            if let Some(v) = v.filter(|v| truthy(v)) {
                result.push((id, self.marshaller.unmarshall(&v)?));
            }
        }
        Ok(result)
    }

    fn do_have(&mut self, id: &str) -> Result<bool, String> {
        Ok(match &mut self.redis {
            RedisClient::Redis(r) => r.get()?.exists(id)?,
            RedisClient::Array(a) => a.exists(id)?,
            RedisClient::Cluster(c) => c.get()?.exists(id)?,
        } != 0)
    }

    fn do_clear(&mut self, namespace: &str) -> Result<bool, String> {
        let mut cleared = true;
        for h in self.hosts()? {
            if namespace.is_empty() {
                cleared = self.host(&h)?.flush_db()? && cleared;
                continue;
            }
            let info = self.host(&h)?.info("Server")?;
            let version = info.as_ref().and_then(|i| i.get("redis_version").cloned()).unwrap_or_default();
            let prefix = self.host_prefix(&h)?;
            let prefix_len = prefix.len();
            let pattern = format!("{}*", addcslashes(&format!("{prefix}{namespace}")));

            if !version_at_least(&version, 2, 8) {
                // KEYS and UNLINK/DEL in batches of 5000 (the Lua script of Redis < 2.8)
                let redis = self.host(&h)?;
                let keys = match redis.call(vec![b"KEYS".to_vec(), pattern.into_bytes()])? {
                    Reply::Array(Some(k)) => k.into_iter().filter_map(|k| if let Reply::Bulk(Some(k)) = k { Some(k) } else { None }).collect::<Vec<_>>(),
                    _ => {
                        cleared = false;
                        continue;
                    }
                };
                let unlink = if version_at_least(&version, 4, 0) { "UNLINK" } else { "DEL" };
                for chunk in keys.chunks(5000) {
                    let mut args = vec![unlink.as_bytes().to_vec()];
                    args.extend(chunk.iter().cloned());
                    if matches!(redis.call(args)?, Reply::Error(_)) {
                        cleared = false;
                    }
                }
                continue;
            }

            let mut cursor: Option<String> = None;
            loop {
                let keys = self.host(&h)?.scan(&mut cursor, &pattern, 1000)?;
                if let Some(mut keys) = keys.filter(|k| !k.is_empty()) {
                    if prefix_len > 0 {
                        for k in keys.iter_mut() {
                            *k = k.get(prefix_len..).unwrap_or("").to_string();
                        }
                    }
                    self.do_delete(&keys)?;
                }
                if cursor.as_deref().is_none_or(|c| c.is_empty() || c == "0") {
                    break;
                }
            }
        }
        Ok(cleared)
    }

    fn do_delete(&mut self, ids: &[String]) -> Result<bool, String> {
        if ids.is_empty() {
            return Ok(true);
        }
        fn del_like(client: &mut RedisClient, ids: &[String], unlink: bool) -> Result<Option<i64>, String> {
            match client {
                RedisClient::Redis(r) => if unlink { r.get()?.unlink(ids) } else { r.get()?.del(ids) },
                RedisClient::Array(a) => if unlink { a.unlink(ids) } else { a.del(ids) },
                RedisClient::Cluster(c) => if unlink { c.get()?.unlink(ids) } else { c.get()?.del(ids) },
            }
        }
        let mut result = None;
        if UNLINK.load(Ordering::Relaxed) {
            match del_like(&mut self.redis, ids, true) {
                Ok(r) => {
                    UNLINK.store(r.is_some(), Ordering::Relaxed);
                    result = r;
                }
                Err(_) => UNLINK.store(false, Ordering::Relaxed),
            }
        }
        if !UNLINK.load(Ordering::Relaxed) {
            result = del_like(&mut self.redis, ids, false)?;
        }
        Ok(result.is_some())
    }

    fn do_save(&mut self, values: &[(String, V)], lifetime: i64) -> Result<SaveResult, String> {
        let mut failed = vec![];
        let values = self.marshaller.marshall(values, &mut failed)?;
        if values.is_empty() {
            return Ok(SaveResult::Failed(failed));
        }
        // pipeline(): one command after the other on a cluster, a pipeline a node on an array
        let results: Vec<Reply> = match &mut self.redis {
            RedisClient::Cluster(c) => {
                let c = c.get()?;
                let mut out = vec![];
                for (id, value) in &values {
                    out.push(if 0 >= lifetime { c.set(id, value)? } else { c.set_ex(id, lifetime, value)? });
                }
                out
            }
            RedisClient::Array(a) => {
                let targets: Vec<usize> = values.iter().map(|(id, _)| a.target_index(id)).collect();
                let mut order: Vec<usize> = vec![];
                for &t in &targets {
                    if !order.contains(&t) {
                        order.push(t);
                        a.node(t)?.multi_pipeline();
                    }
                }
                for ((id, value), &t) in values.iter().zip(&targets) {
                    let n = a.node(t)?;
                    if 0 >= lifetime { n.set(id, value)? } else { n.set_ex(id, lifetime, value)? };
                }
                let mut replies: Vec<(usize, std::vec::IntoIter<Reply>)> = vec![];
                for &t in &order {
                    replies.push((t, a.node(t)?.exec()?.into_iter()));
                }
                targets.iter().map(|t| replies.iter_mut().find(|(n, _)| n == t).and_then(|(_, r)| r.next()).unwrap_or(Reply::Bulk(None))).collect()
            }
            RedisClient::Redis(r) => {
                let redis = r.get()?;
                redis.multi_pipeline();
                for (id, value) in &values {
                    if 0 >= lifetime {
                        redis.set(id, value)?;
                    } else {
                        redis.set_ex(id, lifetime, value)?;
                    }
                }
                redis.exec()?
            }
        };
        for ((id, _), result) in values.iter().zip(results) {
            if !matches!(result, Reply::Status(ref s) if s == "OK") {
                failed.push(id.clone());
            }
        }
        Ok(SaveResult::Failed(failed))
    }
}

/// version_compare($version, "$major.$minor", '>=')
fn version_at_least(version: &str, major: u32, minor: u32) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (a, b) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    (a, b) >= (major, minor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(dsn: &str) -> ConnectParams {
        create_connection(dsn, &[("lazy".into(), OptionValue::Bool(true))]).unwrap().params().unwrap().clone()
    }

    #[test]
    fn dsn_parsing() {
        let p = params("redis://localhost");
        assert_eq!((p.host.as_str(), p.port, p.dbindex, p.timeout, p.auth), ("localhost", 6379, 0, 30.0, None));
        let p = params("redis://secret@example.com:1234/13?timeout=2.5");
        assert_eq!((p.host.as_str(), p.port, p.dbindex, p.timeout), ("example.com", 1234, 13, 2.5));
        assert_eq!(p.auth, Some(Auth::Password("secret".into())));
        let p = params("redis://user:p%40ss@h/2");
        assert_eq!(p.auth, Some(Auth::Acl("user".into(), "p@ss".into())));
        let p = params("redis:///var/run/redis.sock");
        assert_eq!((p.host.as_str(), p.port, p.dbindex), ("/var/run/redis.sock", 0, 0));
        let p = params("redis://secret@/var/run/redis.sock/13");
        assert_eq!((p.host.as_str(), p.dbindex), ("/var/run/redis.sock", 13));
        assert!(create_connection("memcached://x", &[]).is_err());
        assert_eq!(create_connection("redis://h/x", &[]).err().as_deref(), Some("Invalid Redis DSN: parameter \"dbindex\" must be a number."));
        assert_eq!(create_connection("redis://h/1?dbindex=2", &[]).err().as_deref(), Some("Invalid Redis DSN: path and query \"dbindex\" parameters mismatch."));
        assert_eq!(create_connection("redis://127.0.0.1:1", &[]).err().as_deref(), Some("Redis connection failed: Connection refused"));
    }

    /// the messages are PHP's (Symfony 7.4 with Predis)
    #[test]
    fn dsn_errors_and_clients() {
        let err = |dsn: &str| create_connection(dsn, &[("lazy".into(), OptionValue::Bool(true))]).err();
        assert_eq!(err("redis:?host[a:1]&redis_cluster=1&redis_sentinel=x").as_deref(), Some("Cannot use both \"cluster\" and \"sentinel\" at the same time."));
        assert_eq!(err("rediss://h?ssl[verify_peer]=maybe").as_deref(), Some("Invalid Redis DSN: parameter \"ssl[verify_peer]\" must be a boolean."));
        assert_eq!(err("redis://h?class=Foo").as_deref(), Some("Class \"Foo\" does not exist."));
        assert_eq!(err("redis://h?cluster=maybe").as_deref(), Some("Invalid Redis DSN: parameter \"cluster\" must be a boolean."));
        let lazy = [("lazy".into(), OptionValue::Bool(true))];
        assert!(matches!(create_connection("redis:?host[a:1]&host[b:2]", &lazy).unwrap(), RedisClient::Array(_)));
        assert!(matches!(create_connection("redis:?host[a:1]&host[b:2]&redis_cluster=1", &lazy).unwrap(), RedisClient::Cluster(_)));
        let p = params("rediss://s1:26379/3?redis_sentinel=mymaster&ssl[verify_peer]=0&ssl[cafile]=/ca.pem&auth=sentinelpw");
        assert_eq!(p.host, "tls://s1");
        assert_eq!(p.ssl, Some(vec![("verify_peer".into(), String::new()), ("cafile".into(), "/ca.pem".into())]));
        let s = p.sentinel.unwrap();
        assert_eq!((s.master.as_str(), s.hosts, s.auth), ("mymaster", vec![("tls://s1".into(), 26379)], Some(Auth::Password("sentinelpw".into()))));
        assert_eq!((p.auth, p.dbindex), (Some(Auth::Password("sentinelpw".into())), 3));
    }
}
