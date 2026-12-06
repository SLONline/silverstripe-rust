//! The process-wide state of phpredis' persistent connections (library.c, backoff.c): the
//! `redis.pconnect.*` ini settings, the connection pools of pconnect() (`redis_sock_get_connection_pool`,
//! one `ConnectionPool` per "phpredis_<host>:<port>[…]" id with its idle streams and the number of
//! open ones), the persistent streams of PHP's `EG(persistent_list)` that pconnect() reuses by id when
//! pooling is disabled (`php_stream_xport_create` with a persistent id), `redis_uniqid()` for the
//! liveness ECHO, the reconnect backoff algorithms of backoff.c and the socket liveness checks of PHP's
//! streams (`PHP_STREAM_OPTION_CHECK_LIVENESS`, `php_stream_eof`).

use std::collections::{HashMap, VecDeque};
use std::io::BufReader;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::redis::Stream;
use crate::zval::atol;

/// the `redis.pconnect.*` ini settings (PHP_INI_ALL, as strings like PHP keeps them)
struct Ini {
    values: HashMap<&'static str, String>,
}

const INI_DEFAULTS: [(&str, &str); 6] = [
    ("redis.pconnect.pooling_enabled", "1"),
    ("redis.pconnect.connection_limit", "0"),
    ("redis.pconnect.echo_check_liveness", "1"),
    ("redis.pconnect.pool_detect_dirty", "0"),
    ("redis.pconnect.pool_poll_timeout", "0"),
    ("redis.pconnect.pool_pattern", ""),
];

fn ini() -> MutexGuard<'static, Ini> {
    static INI: OnceLock<Mutex<Ini>> = OnceLock::new();
    INI.get_or_init(|| Mutex::new(Ini { values: INI_DEFAULTS.iter().map(|(k, v)| (*k, v.to_string())).collect() }))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// ini_set() of a `redis.pconnect.*` setting: the old value, None for an unknown name
pub fn ini_set(name: &str, value: &str) -> Option<String> {
    let mut i = ini();
    let key = INI_DEFAULTS.iter().find(|(k, _)| *k == name)?.0;
    i.values.insert(key, value.to_string())
}

/// ini_get() of a `redis.pconnect.*` setting
pub fn ini_get(name: &str) -> Option<String> {
    ini().values.get(name).cloned()
}

/// INI_INT(): the setting as a number (strtol of its text)
pub(crate) fn ini_int(name: &str) -> i64 {
    ini_get(name).map(|v| atol(v.trim().as_bytes())).unwrap_or(0)
}

/// a ConnectionPool: the idle streams (a zend_llist: returned ones are prepended, the last one is
/// taken) and the number of open streams of the pool
#[derive(Default)]
pub(crate) struct ConnectionPool {
    pub(crate) list: VecDeque<BufReader<Stream>>,
    pub(crate) nb_active: i64,
}

/// the pools, by the id of redis_pool_spprintf()
pub(crate) fn pools() -> MutexGuard<'static, HashMap<String, ConnectionPool>> {
    static POOLS: OnceLock<Mutex<HashMap<String, ConnectionPool>>> = OnceLock::new();
    POOLS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// the persistent streams by persistent id (PHP's EG(persistent_list) of the socket streams that
/// pconnect() opens with pooling disabled): every \Redis that uses one has a handle of the same socket
pub(crate) fn persistent_list() -> MutexGuard<'static, HashMap<String, Stream>> {
    static LIST: OnceLock<Mutex<HashMap<String, Stream>>> = OnceLock::new();
    LIST.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// REDIS_G(salt): the random salt of the hashed credentials in a pool id
fn salt() -> &'static str {
    static SALT: OnceLock<String> = OnceLock::new();
    SALT.get_or_init(|| format!("{:016x}{:016x}", random_u64(), random_u64()))
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// redis_pool_spprintf(): "phpredis_<host>:<port>" and what redis.pconnect.pool_pattern adds: `i` the
/// persistent id, `u` the user, `p` a hash of the password, `a` a hash of user and password
pub(crate) fn pool_id(host: &str, port: i64, persistent_id: Option<&str>, user: Option<&[u8]>, pass: Option<&[u8]>) -> String {
    let mut id = format!("phpredis_{host}:{port}");
    let pattern = ini_get("redis.pconnect.pool_pattern").unwrap_or_default();
    for c in pattern.chars() {
        match c {
            'i' => {
                if let Some(p) = persistent_id {
                    id.push(':');
                    id.push_str(p);
                }
            }
            'u' => {
                id.push(':');
                if let Some(u) = user {
                    id.push_str(&String::from_utf8_lossy(u));
                }
            }
            'p' => {
                if let Some(p) = pass {
                    id.push(':');
                    id.push_str(&sha256_hex(&[p, salt().as_bytes()].concat()));
                }
            }
            'a' => {
                if user.is_some() || pass.is_some() {
                    id.push(':');
                    id.push_str(&sha256_hex(&[user.unwrap_or_default(), pass.unwrap_or_default(), salt().as_bytes()].concat()));
                }
            }
            _ => {}
        }
    }
    id
}

/// redis_uniqid(): "phpredis:<seconds %08lx><microseconds %05lx>:<counter %08lx>"
pub(crate) fn uniqid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("phpredis:{:08x}{:05x}:{:08x}", now.as_secs(), now.subsec_micros(), COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// a pseudo-random number (php_mt_rand stands for it: the values are not observable)
fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(SEQ.fetch_add(1, Ordering::Relaxed));
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    h.finish()
}

/// random_range() of backoff.c: php_mt_rand_range(min, max), the bounds swapped when max < min
fn random_range(min: u64, max: u64) -> u64 {
    let (lo, hi) = if max < min { (max, min) } else { (min, max) };
    if hi - lo == u64::MAX {
        return random_u64();
    }
    lo + random_u64() % (hi - lo + 1)
}

/// The number of backoff algorithms (REDIS_BACKOFF_ALGORITHMS).
pub const BACKOFF_ALGORITHMS: i64 = 7;

/// struct RedisBackoff: the algorithm and its base, cap and last delay, in microseconds
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Backoff {
    pub(crate) algorithm: i64,
    pub(crate) base: u64,
    pub(crate) cap: u64,
    pub(crate) previous_backoff: u64,
}

impl Backoff {
    /// redis_initialize_backoff(): the default algorithm, base and cap the retry interval (µs)
    pub(crate) fn new(retry_interval: u64) -> Backoff {
        Backoff { algorithm: 0, base: retry_interval, cap: retry_interval, previous_backoff: 0 }
    }

    /// redis_backoff_reset()
    pub(crate) fn reset(&mut self) {
        self.previous_backoff = 0;
    }

    fn exp(&self, retry_index: u32) -> u64 {
        let pow = retry_index.min(10);
        self.base.wrapping_mul(1u64 << pow)
    }

    /// redis_backoff_compute(): the delay (µs) before the retry `retry_index`
    pub(crate) fn compute(&mut self, retry_index: u32) -> u64 {
        match self.algorithm {
            // redis_default_backoff
            0 => {
                let backoff = if retry_index != 0 { self.base } else { random_range(0, self.base) };
                self.cap.min(backoff)
            }
            // redis_decorrelated_jitter_backoff
            1 => {
                self.previous_backoff = random_range(self.base, self.previous_backoff.wrapping_mul(3));
                self.cap.min(self.previous_backoff)
            }
            // redis_full_jitter_backoff
            2 => {
                let cap = self.cap.min(self.exp(retry_index));
                random_range(0, cap)
            }
            // redis_equal_jitter_backoff
            3 => {
                let temp = self.cap.min(self.exp(retry_index));
                temp / 2 + random_range(0, temp) / 2
            }
            // redis_exponential_backoff
            4 => self.cap.min(self.exp(retry_index)),
            // redis_uniform_backoff
            5 => self.cap.min(random_range(0, self.base)),
            // redis_constant_backoff
            _ => self.cap.min(self.base),
        }
    }
}

impl Stream {
    fn raw_fd(&self) -> i32 {
        match self {
            Stream::Tcp(s) => s.as_raw_fd(),
            Stream::Unix(s) => s.as_raw_fd(),
            Stream::Tls(s) => s.sock.as_raw_fd(),
        }
    }

    /// PHP_STREAM_OPTION_CHECK_LIVENESS with a zero timeout: a peek that does not wait; the socket is
    /// dead when the peer closed it (0 bytes) or on an error other than "would block"
    pub(crate) fn is_alive(&self) -> bool {
        let mut b = [0u8; 1];
        // SAFETY: recv() into a 1-byte buffer on the stream's own descriptor
        let n = unsafe { libc::recv(self.raw_fd(), b.as_mut_ptr().cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
        if n == 0 {
            return false;
        }
        if n < 0 {
            let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            return e == libc::EWOULDBLOCK || e == libc::EAGAIN || e == libc::EMSGSIZE;
        }
        true
    }

    /// a poll for readability within `timeout_ms` (redis_stream_detect_dirty)
    pub(crate) fn readable_within(&self, timeout_ms: i32) -> bool {
        let mut p = libc::pollfd { fd: self.raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd for the stream's own descriptor
        unsafe { libc::poll(&mut p, 1, timeout_ms.max(0)) != 0 }
    }

    /// another handle of the same socket (the persistent list shares one stream between \Redis
    /// objects); None for TLS, whose session state cannot be shared
    pub(crate) fn try_clone(&self) -> Option<Stream> {
        match self {
            Stream::Tcp(s) => s.try_clone().ok().map(Stream::Tcp),
            Stream::Unix(s) => s.try_clone().ok().map(Stream::Unix),
            Stream::Tls(_) => None,
        }
    }

    /// php_stream_pclose() of a shared stream: the socket is closed for every handle
    pub(crate) fn shutdown(&self) {
        let _ = match self {
            Stream::Tcp(s) => s.shutdown(std::net::Shutdown::Both),
            Stream::Unix(s) => s.shutdown(std::net::Shutdown::Both),
            Stream::Tls(s) => s.sock.shutdown(std::net::Shutdown::Both),
        };
    }
}

/// php_stream_eof() of a buffered stream: not at the end while data is buffered, otherwise the
/// liveness check
pub(crate) fn stream_eof(r: &BufReader<Stream>) -> bool {
    if !r.buffer().is_empty() {
        return false;
    }
    !r.get_ref().is_alive()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff() {
        let mut b = Backoff { algorithm: 4, base: 100, cap: 350, previous_backoff: 0 };
        assert_eq!((0..5).map(|i| b.compute(i)).collect::<Vec<_>>(), vec![100, 200, 350, 350, 350]);
        b.algorithm = 6;
        assert_eq!(b.compute(3), 100);
        b.algorithm = 0;
        assert_eq!(b.compute(1), 100);
        assert!(b.compute(0) <= 100);
        b.algorithm = 1;
        let d = b.compute(0);
        assert!(d <= 100);
        assert!(uniqid().starts_with("phpredis:"));
    }
}
