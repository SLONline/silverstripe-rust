//! `\RedisSentinel` (phpredis 6.1, redis_sentinel.c and sentinel_library.c): a \Redis socket to a
//! Sentinel (127.0.0.1:26379 unless the options say otherwise, connected with the first command) and
//! its SENTINEL commands. [`RedisSentinel::call_method`] runs its methods over PHP values; the typed
//! API (`new`, `get_master_addr_by_name`) serves the Rust callers (Symfony Cache).

use crate::methods::{check_args, write_back, Custom};
use crate::redis::{Auth, Decode, Exception, Redis, Reply, Res, H};
use crate::tls::SslOptions;
use crate::zval::Zval;

/// the `$options` of `new RedisSentinel($options)`
#[derive(Clone, Debug, Default)]
pub struct SentinelOptions {
    /// `host`.
    pub host: String,
    /// `port`.
    pub port: u16,
    /// `connectTimeout`.
    pub connect_timeout: f64,
    /// `readTimeout`.
    pub read_timeout: f64,
    /// `auth`.
    pub auth: Option<Auth>,
    /// The `ssl` options of the stream context.
    pub ssl: Option<SslOptions>,
}

/// \RedisSentinel: the connection is made with the first command
pub struct RedisSentinel {
    options: Option<SentinelOptions>,
    redis: Redis,
}

impl RedisSentinel {
    /// new RedisSentinel($options) of the typed API
    pub fn new(options: SentinelOptions) -> RedisSentinel {
        let mut redis = Redis::new();
        redis.sentinel = true;
        RedisSentinel { options: Some(options), redis }
    }

    /// `new RedisSentinel($options)`: redis_sock_create() for 127.0.0.1:26379, then
    /// redis_sock_configure() of the options (ValueError for a bad one); not connected
    pub fn construct(options: &Zval) -> Res<RedisSentinel> {
        let mut redis = Redis::new();
        redis.sentinel = true;
        redis.host = "127.0.0.1".into();
        redis.port = 26379;
        redis.has_sock = true;
        if let Zval::Arr(o) = options {
            redis.configure("RedisSentinel", o)?;
        }
        Ok(RedisSentinel { options: None, redis })
    }

    /// the warnings (E_WARNING) of the last call
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.redis.warnings)
    }

    /// $sentinel->$name(...$args): the PHP return value or the exception it throws
    pub fn call_method(&mut self, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        self.redis.warnings.clear();
        // ping() parses no arguments (redis_empty_cmd), whatever its signature says
        let mut none = vec![];
        let (sig, a) = check_args("RedisSentinel", name, if name.eq_ignore_ascii_case("ping") { &mut none } else { args })?;
        write_back(&sig, &a, args);
        let s = |x: &str| x.as_bytes().to_vec();
        // redis_sentinel_cmd: SENTINEL <kw>; redis_sentinel_str_cmd: SENTINEL <kw> <name>
        let str_cmd = |kw: &str| vec![s("SENTINEL"), s(kw), a.v[0].to_bytes()];
        let r = &mut self.redis;
        match sig.name.as_str() {
            "__construct" => {
                let warnings = std::mem::take(&mut r.warnings);
                *self = RedisSentinel::construct(&a.v[0])?;
                self.redis.warnings.splice(0..0, warnings);
                Ok(Zval::Null)
            }
            "ckquorum" => r.run(str_cmd("ckquorum"), H::Bool),
            "failover" => r.run(str_cmd("failover"), H::Bool),
            "flushconfig" => r.run(vec![s("SENTINEL"), s("flushconfig")], H::Bool),
            "getMasterAddrByName" => r.run(str_cmd("get-master-addr-by-name"), H::Mbulk(false)),
            "master" => r.run(str_cmd("master"), H::Zipped(false, Decode::None)),
            "masters" => r.run(vec![s("SENTINEL"), s("masters")], H::Custom(Custom::SentinelAssoc)),
            "myid" => r.run(vec![s("SENTINEL"), s("myid")], H::Str(true)),
            "ping" => r.run(vec![s("ping")], H::Bool),
            "reset" => r.run(str_cmd("reset"), H::Long),
            "sentinels" => r.run(str_cmd("sentinels"), H::Custom(Custom::SentinelAssoc)),
            "slaves" => r.run(str_cmd("slaves"), H::Custom(Custom::SentinelAssoc)),
            _ => Err(Exception { class: "Error", message: format!("Call to undefined method RedisSentinel::{name}()") }),
        }
    }

    fn redis(&mut self) -> Result<&mut Redis, String> {
        if !self.redis.is_connected()
            && let Some(o) = &self.options
        {
            let o = o.clone();
            self.redis.connect_with(&o.host, o.port, o.connect_timeout, o.read_timeout, o.auth.as_ref(), o.ssl.as_ref())?;
        }
        Ok(&mut self.redis)
    }

    /// getMasterAddrByName($master): `[$ip, $port]` as the bulk strings of the reply; None is false. Err is
    /// the RedisException of a failed connection.
    pub fn get_master_addr_by_name(&mut self, master: &str) -> Result<Option<(String, String)>, String> {
        let reply = self.redis()?.call(vec![b"SENTINEL".to_vec(), b"get-master-addr-by-name".to_vec(), master.as_bytes().to_vec()])?;
        Ok(match reply {
            Reply::Array(Some(items)) if items.len() == 2 => match (&items[0], &items[1]) {
                (Reply::Bulk(Some(h)), Reply::Bulk(Some(p))) => Some((String::from_utf8_lossy(h).into_owned(), String::from_utf8_lossy(p).into_owned())),
                _ => None,
            },
            _ => None,
        })
    }
}
