//! `\RedisSentinel` (phpredis 6): a connection to a Sentinel and the commands Symfony asks it.

use crate::redis::{Auth, Redis, Reply};
use crate::tls::SslOptions;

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
    options: SentinelOptions,
    redis: Redis,
}

impl RedisSentinel {
    /// new RedisSentinel($options)
    pub fn new(options: SentinelOptions) -> RedisSentinel {
        RedisSentinel { options, redis: Redis::new() }
    }

    fn redis(&mut self) -> Result<&mut Redis, String> {
        if !self.redis.is_connected() {
            let o = &self.options;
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
