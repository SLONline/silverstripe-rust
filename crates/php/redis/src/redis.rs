//! `\Redis` (phpredis 6.1): the connection (TCP, TLS, Unix socket), the RESP reading primitives of
//! phpredis' library.c (they read a reply as phpredis does, line by line, so that a reply a method does
//! not expect gives the same value), the options (serializer, prefix, scan, reply literal, null
//! multi-bulk, timeouts, keepalive, retries), the ATOMIC / MULTI / PIPELINE modes and the error
//! handling (getLastError(), the errors that throw a RedisException). The methods themselves are in
//! crate::methods; this module also keeps the typed API the cache adapters use (call(), mget(), …).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::pool::{self, Backoff};
use crate::serial;
use crate::zval::{atof, atol, PhpArray, Zval};

/// Redis::OPT_* / SERIALIZER_* / SCAN_* / ATOMIC, MULTI, PIPELINE
pub const OPT_SERIALIZER: i64 = 1;
/// `\Redis::OPT_PREFIX`.
pub const OPT_PREFIX: i64 = 2;
/// `\Redis::OPT_READ_TIMEOUT`.
pub const OPT_READ_TIMEOUT: i64 = 3;
/// `\Redis::OPT_SCAN`.
pub const OPT_SCAN: i64 = 4;
/// `\Redis::OPT_TCP_KEEPALIVE`.
pub const OPT_TCP_KEEPALIVE: i64 = 6;
/// `\Redis::OPT_COMPRESSION`.
pub const OPT_COMPRESSION: i64 = 7;
/// `\Redis::OPT_REPLY_LITERAL`.
pub const OPT_REPLY_LITERAL: i64 = 8;
/// `\Redis::OPT_COMPRESSION_LEVEL`.
pub const OPT_COMPRESSION_LEVEL: i64 = 9;
/// `\Redis::OPT_NULL_MULTIBULK_AS_NULL`.
pub const OPT_NULL_MULTIBULK_AS_NULL: i64 = 10;
/// `\Redis::OPT_MAX_RETRIES`.
pub const OPT_MAX_RETRIES: i64 = 11;
/// `\Redis::OPT_BACKOFF_ALGORITHM`.
pub const OPT_BACKOFF_ALGORITHM: i64 = 12;
/// `\Redis::OPT_BACKOFF_BASE`.
pub const OPT_BACKOFF_BASE: i64 = 13;
/// `\Redis::OPT_BACKOFF_CAP`.
pub const OPT_BACKOFF_CAP: i64 = 14;
/// `\Redis::SERIALIZER_NONE`.
pub const SERIALIZER_NONE: i64 = 0;
/// `\Redis::SERIALIZER_PHP`.
pub const SERIALIZER_PHP: i64 = 1;
/// `\Redis::SERIALIZER_IGBINARY`.
pub const SERIALIZER_IGBINARY: i64 = 2;
/// `\Redis::SERIALIZER_JSON`.
pub const SERIALIZER_JSON: i64 = 4;
/// `\Redis::SCAN_NORETRY`.
pub const SCAN_NORETRY: i64 = 0;
/// `\Redis::SCAN_RETRY`.
pub const SCAN_RETRY: i64 = 1;
/// `\Redis::SCAN_PREFIX`.
pub const SCAN_PREFIX: i64 = 2;
/// `\Redis::SCAN_NOPREFIX`.
pub const SCAN_NOPREFIX: i64 = 3;
/// `\Redis::ATOMIC`.
pub const ATOMIC: i64 = 0;
/// `\Redis::MULTI`.
pub const MULTI: i64 = 1;
/// `\Redis::PIPELINE`.
pub const PIPELINE: i64 = 2;

/// the class constants of `\Redis`, as ReflectionClass::getConstants() lists them
pub const CONSTANTS: &[(&str, i64)] = &[
    ("REDIS_NOT_FOUND", 0),
    ("REDIS_STRING", 1),
    ("REDIS_SET", 2),
    ("REDIS_LIST", 3),
    ("REDIS_ZSET", 4),
    ("REDIS_HASH", 5),
    ("REDIS_STREAM", 6),
    ("ATOMIC", 0),
    ("MULTI", 1),
    ("PIPELINE", 2),
    ("OPT_SERIALIZER", 1),
    ("OPT_PREFIX", 2),
    ("OPT_READ_TIMEOUT", 3),
    ("OPT_TCP_KEEPALIVE", 6),
    ("OPT_COMPRESSION", 7),
    ("OPT_REPLY_LITERAL", 8),
    ("OPT_COMPRESSION_LEVEL", 9),
    ("OPT_NULL_MULTIBULK_AS_NULL", 10),
    ("SERIALIZER_NONE", 0),
    ("SERIALIZER_PHP", 1),
    ("SERIALIZER_IGBINARY", 2),
    ("SERIALIZER_JSON", 4),
    ("COMPRESSION_NONE", 0),
    ("OPT_SCAN", 4),
    ("SCAN_RETRY", 1),
    ("SCAN_NORETRY", 0),
    ("SCAN_PREFIX", 2),
    ("SCAN_NOPREFIX", 3),
    ("OPT_MAX_RETRIES", 11),
    ("OPT_BACKOFF_ALGORITHM", 12),
    ("BACKOFF_ALGORITHM_DEFAULT", 0),
    ("BACKOFF_ALGORITHM_CONSTANT", 6),
    ("BACKOFF_ALGORITHM_UNIFORM", 5),
    ("BACKOFF_ALGORITHM_EXPONENTIAL", 4),
    ("BACKOFF_ALGORITHM_FULL_JITTER", 2),
    ("BACKOFF_ALGORITHM_EQUAL_JITTER", 3),
    ("BACKOFF_ALGORITHM_DECORRELATED_JITTER", 1),
    ("OPT_BACKOFF_BASE", 13),
    ("OPT_BACKOFF_CAP", 14),
];

/// a RESP2 reply (the typed API)
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// `+status`.
    Status(String),
    /// `-error`.
    Error(String),
    /// `:integer`.
    Int(i64),
    /// `$bulk` (`None`: the null bulk string).
    Bulk(Option<Vec<u8>>),
    /// `*array` (`None`: the null array).
    Array(Option<Vec<Reply>>),
}

impl Reply {
    /// phpredis' boolean reply: +OK (or any status) is true, an error false
    pub fn as_bool(&self) -> bool {
        matches!(self, Reply::Status(_)) || matches!(self, Reply::Int(i) if *i != 0)
    }
}

/// an exception a method throws: the class (RedisException, TypeError, ArgumentCountError, ValueError)
/// and the message
#[derive(Clone, Debug, PartialEq)]
pub struct Exception {
    /// The exception class (`RedisException`, `TypeError`, …).
    pub class: &'static str,
    /// The exception message.
    pub message: String,
}

impl Exception {
    /// A `RedisException`.
    pub fn redis(m: impl Into<String>) -> Exception {
        Exception { class: "RedisException", message: m.into() }
    }
}

/// The result of a method: the value, or the exception it throws.
pub type Res<T> = Result<T, Exception>;

pub(crate) enum Stream {
    Tcp(TcpStream),
    Unix(UnixStream),
    Tls(Box<crate::tls::TlsStream>),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.read(buf),
            Stream::Unix(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Stream::Tcp(s) => s.write(buf),
            Stream::Unix(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Stream::Tcp(s) => s.flush(),
            Stream::Unix(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

impl Stream {
    pub(crate) fn set_read_timeout(&self, t: Option<Duration>) {
        let _ = match self {
            Stream::Tcp(s) => s.set_read_timeout(t),
            Stream::Unix(s) => s.set_read_timeout(t),
            Stream::Tls(s) => s.sock.set_read_timeout(t),
        };
    }
}

/// the auth of connect()'s context, or of auth(): a password or [user, password]
#[derive(Clone, Debug, PartialEq)]
pub enum Auth {
    /// `auth($password)`.
    Password(String),
    /// `auth([$user, $password])`.
    Acl(String, String),
}

/// how a reply turns into the PHP value: the reply callbacks of phpredis (library.c), queued in MULTI
/// and PIPELINE mode
#[derive(Clone, Debug)]
pub(crate) enum H {
    /// redis_boolean_response: a status reply is true
    Bool,
    /// the boolean reply of WATCH (true) / UNWATCH (false): `watching` is set on success
    Watch(bool),
    /// the boolean reply of SELECT: the database number is kept on success
    Select(i64),
    /// the boolean reply of AUTH: the credentials are kept on success
    Auth(Zval),
    /// redis_1_response: ":1…" is true
    One,
    /// redis_long_response
    Long,
    /// redis_string_response (unserialized) or redis_ping_response (as is)
    Str(bool),
    /// redis_bulk_double_response
    Double,
    /// redis_type_response
    Type,
    /// redis_info_response
    Info,
    /// redis_client_list_reply / CLIENT INFO
    ClientList,
    ClientInfo,
    /// redis_sock_read_multibulk_reply (unserialized) or the _raw variant
    Mbulk(bool),
    /// the zipped multi-bulk replies: keys (unserialized?) and the values as the decoding says
    Zipped(bool, Decode),
    /// redis_mbulk_reply_assoc: the values of the fields asked (HMGET)
    Assoc(Vec<Zval>),
    /// redis_read_variant_reply (status true, or as text with OPT_REPLY_LITERAL)
    Variant,
    /// redis_read_raw_variant_reply: a status reply as text
    RawVariant,
    /// LPOS without / with COUNT
    Lpos(bool),
    /// a command queued inside MULTI within a pipeline: its +QUEUED is consumed, no result
    Queued,
    /// EXEC inside a pipeline after MULTI: the transaction result with these callbacks
    PipelineExec(Vec<H>),
    /// a custom reply decoder of crate::methods
    Custom(crate::methods::Custom),
    /// the reply that the next mode switch makes: MULTI in pipeline mode
    MultiStart,
}

/// how the values of a zipped reply are decoded
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Decode {
    None,
    Unpack,
    Int,
    Double,
}

/// redis_sock->status (REDIS_SOCK_STATUS_*)
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Status {
    Failed,
    Disconnected,
    Connected,
    Authenticated,
    Ready,
}

/// \Redis
pub struct Redis {
    pub(crate) conn: Option<BufReader<Stream>>,
    pub(crate) host: String,
    pub(crate) port: u16,
    /// connect() or pconnect() was called (getHost() etc. answer)
    pub(crate) has_sock: bool,
    /// redis_sock->status: AUTH and SELECT follow on a connected socket before the first command;
    /// FAILED after a lost connection that could not be reconnected
    pub(crate) status: Status,
    /// WATCH succeeded (a lost connection is not reconnected then)
    pub(crate) watching: bool,
    /// a RedisSentinel's connection (redis_sock->sentinel)
    pub(crate) sentinel: bool,
    /// a failed connect() freed the socket: everything fails with "Redis server went away"
    pub(crate) freed: bool,
    pub(crate) timeout: f64,
    pub(crate) read_timeout: f64,
    pub(crate) persistent_id: Option<String>,
    pub(crate) persistent: bool,
    pub(crate) ssl: Option<crate::tls::SslOptions>,
    pub(crate) auth: Option<Zval>,
    pub(crate) dbnum: i64,
    pub(crate) last_error: Option<Vec<u8>>,
    pub(crate) mode: i64,
    pub(crate) pipeline_buf: Vec<u8>,
    pub(crate) callbacks: Vec<H>,
    /// in a pipeline: the callbacks of the MULTI being queued (None outside)
    pub(crate) pipeline_multi: Option<Vec<H>>,
    pub(crate) serializer: i64,
    pub(crate) prefix: Option<Vec<u8>>,
    pub(crate) scan: i64,
    pub(crate) reply_literal: bool,
    pub(crate) null_mbulk_as_null: bool,
    pub(crate) compression_level: i64,
    pub(crate) tcp_keepalive: i64,
    pub(crate) max_retries: i64,
    /// connect()'s retry interval in microseconds
    pub(crate) retry_interval: u64,
    pub(crate) backoff: Backoff,
    pub(crate) tx: i64,
    pub(crate) rx: i64,
    /// the warnings (E_WARNING) the last call raised
    pub warnings: Vec<String>,
    /// a reply line already read (by RedisCluster's cluster_check_response()) that the reading
    /// primitives return first
    pub(crate) pushback: Option<Vec<u8>>,
    // the typed API's pipeline
    pipeline: Option<Vec<Vec<Vec<u8>>>>,
    options: HashMap<i64, i64>,
}

impl Default for Redis {
    fn default() -> Redis {
        Redis {
            conn: None,
            host: String::new(),
            port: 6379,
            has_sock: false,
            status: Status::Disconnected,
            watching: false,
            sentinel: false,
            freed: false,
            timeout: 0.0,
            read_timeout: 0.0,
            persistent_id: None,
            persistent: false,
            ssl: None,
            auth: None,
            dbnum: 0,
            last_error: None,
            mode: ATOMIC,
            pipeline_buf: vec![],
            callbacks: vec![],
            pipeline_multi: None,
            serializer: SERIALIZER_NONE,
            prefix: None,
            scan: SCAN_NORETRY,
            reply_literal: false,
            null_mbulk_as_null: false,
            compression_level: 0,
            tcp_keepalive: 0,
            max_retries: 10,
            retry_interval: 0,
            backoff: Backoff::new(0),
            tx: 0,
            rx: 0,
            warnings: vec![],
            pushback: None,
            pipeline: None,
            options: HashMap::new(),
        }
    }
}

impl Drop for Redis {
    /// PHP_METHOD(Redis, __destruct) (DISCARD of an open MULTI) and free_redis_object(): the socket
    /// is disconnected without force, so a pconnect() stream goes back to its pool
    fn drop(&mut self) {
        if self.mode & MULTI != 0 && self.mode & PIPELINE == 0 {
            if self.conn.is_some() && self.send(&command(&[arg("DISCARD")])).is_ok() {
                let _ = self.gets();
            }
            self.callbacks.clear();
        }
        self.disconnect(false, true);
    }
}

/// the RESP of a command
pub(crate) fn command(args: &[Vec<u8>]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        out.extend_from_slice(a);
        out.extend_from_slice(b"\r\n");
    }
    out
}

fn arg(s: impl AsRef<[u8]>) -> Vec<u8> {
    s.as_ref().to_vec()
}

/// the message of a failed connect() (php_network "Connection refused" …)
fn connect_error(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::ConnectionRefused => "Connection refused".into(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "Connection timed out".into(),
        std::io::ErrorKind::NotFound => "No such file or directory".into(),
        _ => e.to_string(),
    }
}

impl Redis {
    /// `new Redis()`: not connected.
    pub fn new() -> Redis {
        Redis::default()
    }

    // ---- the connection ----

    /// connect($host, $port, $timeout, $persistent_id, $retry_interval, $read_timeout, ['auth' => …]):
    /// Err is the RedisException
    pub fn connect(&mut self, host: &str, port: u16, timeout: f64, read_timeout: f64, auth: Option<&Auth>) -> Result<bool, String> {
        self.connect_with(host, port, timeout, read_timeout, auth, None)
    }

    /// connect() with the context `['auth' => …, 'stream' => $ssl]`: a `tls://` host (or any host with a
    /// stream context, as phpredis picks the "ssl" scheme then) is connected over TLS
    pub fn connect_with(&mut self, host: &str, port: u16, timeout: f64, read_timeout: f64, auth: Option<&Auth>, ssl: Option<&crate::tls::SslOptions>) -> Result<bool, String> {
        self.disconnect(false, true);
        self.host = host.to_string();
        self.port = port;
        self.has_sock = true;
        self.timeout = timeout;
        self.read_timeout = read_timeout;
        self.ssl = ssl.cloned();
        self.auth = auth.map(|a| match a {
            Auth::Password(p) => Zval::str(p),
            Auth::Acl(u, p) => Zval::Arr(PhpArray::list([Zval::str(u), Zval::str(p)])),
        });
        self.open().map_err(|e| e.message)?;
        Ok(true)
    }

    /// redis_sock_server_open(): the socket, then AUTH and SELECT of the kept credentials and database
    /// (an AUTH failure is an error with its message)
    pub(crate) fn open(&mut self) -> Res<()> {
        self.open_socket()?;
        if let Err(e) = self.prepare()? {
            self.set_err(&e);
            self.disconnect(true, true);
            return Err(Exception::redis(cstr(&e)));
        }
        Ok(())
    }

    /// redis_sock_server_open() without the exception of redis_sock_get(): connected, AUTH, SELECT
    pub(crate) fn server_open(&mut self) -> Res<()> {
        if self.status == Status::Failed {
            return Err(Exception::redis("Redis server went away"));
        }
        if self.conn.is_none() {
            self.sock_connect()?;
        }
        match self.prepare()? {
            Ok(()) => Ok(()),
            Err(e) => Err(Exception::redis(cstr(&e))),
        }
    }

    /// the socket only: AUTH and SELECT follow before the first command ([`Redis::prepare`])
    pub(crate) fn open_socket(&mut self) -> Res<()> {
        self.sock_connect()
    }

    /// the address php_stream_xport_create() gets: "tcp://host:port" ("ssl" with a stream context or
    /// as the given scheme, "[ipv6]"), "unix://path" for a path
    fn xport_address(&self) -> String {
        let (scheme, address) = match self.host.split_once("://") {
            Some((s, a)) => (s.to_string(), a.to_string()),
            None => ((if self.ssl.is_some() { "ssl" } else { "tcp" }).to_string(), self.host.clone()),
        };
        if address.starts_with('/') && self.port < 1 {
            return format!("unix://{address}");
        }
        let port = if self.port == 0 { 6379 } else { self.port };
        if address.contains(':') && !address.contains('[') {
            format!("{scheme}://[{address}]:{port}")
        } else {
            format!("{scheme}://{address}:{port}")
        }
    }

    /// the user and password of the kept credentials (redis_sock->user / pass)
    fn credentials(&self) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        match &self.auth {
            Some(Zval::Arr(x)) => {
                let v: Vec<Vec<u8>> = x.values().map(|v| v.to_bytes()).collect();
                match v.len() {
                    0 => (None, None),
                    1 => (None, Some(v[0].clone())),
                    _ => (Some(v[0].clone()), Some(v[1].clone())),
                }
            }
            Some(v) => (None, Some(v.to_bytes())),
            None => (None, None),
        }
    }

    /// the pool of redis_sock_get_connection_pool()
    fn pool_id(&self) -> String {
        let (user, pass) = self.credentials();
        pool::pool_id(&self.host, self.port as i64, self.persistent_id.as_deref(), user.as_deref(), pass.as_deref())
    }

    /// the persistent id of a pconnect() stream without pooling
    fn persistent_key(&self) -> String {
        match &self.persistent_id {
            Some(id) => format!("phpredis:{}:{}", self.xport_address(), id),
            None => format!("phpredis:{}:{:.6}", self.xport_address(), self.timeout),
        }
    }

    /// redis_sock_connect(): a new stream (an idle one of the pool for pconnect(), checked with
    /// redis_sock_check_liveness(); the stream kept under the persistent id with pooling disabled);
    /// the error text is kept as the last error
    pub(crate) fn sock_connect(&mut self) -> Res<()> {
        if self.conn.is_some() {
            self.disconnect(false, true);
        }
        let mut pool_id = None;
        let mut persistent_key = None;
        if self.persistent {
            if pool::ini_int("redis.pconnect.pooling_enabled") != 0 {
                let id = self.pool_id();
                let idle = pool::pools().entry(id.clone()).or_default().list.pop_back();
                if let Some(stream) = idle {
                    self.conn = Some(stream);
                    if self.check_liveness() {
                        return Ok(());
                    }
                    pool::pools().entry(id.clone()).or_default().nb_active -= 1;
                }
                let limit = pool::ini_int("redis.pconnect.connection_limit");
                if limit > 0 && pool::pools().entry(id.clone()).or_default().nb_active >= limit {
                    self.set_err(b"Connection limit reached");
                    return Err(Exception::redis("Connection limit reached"));
                }
                pool_id = Some(id);
            } else {
                persistent_key = Some(self.persistent_key());
            }
        }
        // php_stream_xport_create() with a persistent id: the stream of that id while it is alive
        if let Some(key) = &persistent_key {
            let mut list = pool::persistent_list();
            if let Some(s) = list.get(key) {
                if s.is_alive()
                    && let Some(c) = s.try_clone()
                {
                    drop(list);
                    self.conn = Some(BufReader::new(c));
                    self.after_connect();
                    return Ok(());
                }
                if let Some(dead) = list.remove(key) {
                    dead.shutdown();
                }
            }
        }
        let stream = match self.open_stream() {
            Ok(s) => s,
            Err(e) => {
                self.set_err(e.as_bytes());
                return Err(Exception::redis(e));
            }
        };
        if let Some(key) = persistent_key
            && let Some(c) = stream.try_clone()
        {
            pool::persistent_list().insert(key, c);
        }
        if let Some(id) = pool_id {
            pool::pools().entry(id).or_default().nb_active += 1;
        }
        self.conn = Some(BufReader::new(stream));
        self.after_connect();
        Ok(())
    }

    /// the end of redis_sock_connect(): the read timeout when one is set, status CONNECTED
    fn after_connect(&mut self) {
        if self.read_timeout != 0.0
            && let Some(r) = &self.conn
        {
            r.get_ref().set_read_timeout((self.read_timeout > 0.0).then(|| Duration::from_secs_f64(self.read_timeout)));
        }
        self.status = Status::Connected;
    }

    /// redis_sock_check_liveness(): an idle stream of the pool is alive (and not dirty), then with
    /// redis.pconnect.echo_check_liveness "ECHO phpredis:<uniqid>" (after AUTH with the kept
    /// credentials) must answer with its id; a dead stream is closed
    fn check_liveness(&mut self) -> bool {
        if self.liveness().is_some() {
            return true;
        }
        self.status = Status::Disconnected;
        self.conn = None;
        false
    }

    fn liveness(&mut self) -> Option<()> {
        let r = self.conn.as_mut()?;
        if !r.get_ref().is_alive() {
            return None;
        }
        // redis_stream_detect_dirty()
        let action = pool::ini_int("redis.pconnect.pool_detect_dirty").clamp(0, 2);
        if action != 0 {
            if !r.buffer().is_empty() {
                if action == 1 {
                    return None;
                }
                let n = r.buffer().len();
                r.consume(n);
            }
            let timeout = pool::ini_int("redis.pconnect.pool_poll_timeout").max(0);
            if r.get_ref().readable_within(timeout.min(i32::MAX as i64) as i32) {
                return None;
            }
        }
        self.status = Status::Connected;
        if pool::ini_int("redis.pconnect.echo_check_liveness") == 0 {
            return Some(());
        }
        let mut cmd = vec![];
        let auth = self.auth_command();
        if let Some(a) = &auth {
            cmd.extend_from_slice(a);
        }
        let id = pool::uniqid();
        cmd.extend_from_slice(&command(&[arg("ECHO"), arg(&id)]));
        let r = self.conn.as_mut()?;
        r.get_mut().write_all(&cmd).ok()?;
        self.tx += cmd.len() as i64;
        let mut line = self.raw_line()?;
        if auth.is_some() {
            if line.starts_with(b"+OK") || line.starts_with(b"-ERR Client sent AUTH") {
                line = self.raw_line()?;
            } else if line.starts_with(b"-NOAUTH") {
                // the AUTH failed: the next command fails
                return self.raw_line()?.starts_with(b"-NOAUTH").then_some(());
            } else {
                return None;
            }
            self.status = Status::Authenticated;
        } else if line.starts_with(b"-NOAUTH") {
            return Some(());
        }
        if (self.sentinel && (!line.starts_with(b"-ERR unknown command") || !line.windows(id.len()).any(|w| w == id.as_bytes())))
            || line.first() != Some(&b'$')
            || atol(&line[1..]) != id.len() as i64
        {
            return None;
        }
        let echo = self.raw_line()?;
        echo.starts_with(id.as_bytes()).then_some(())
    }

    /// a reply line without the checks and errors of gets() (the liveness check)
    fn raw_line(&mut self) -> Option<Vec<u8>> {
        let mut line = vec![];
        let n = self.conn.as_mut()?.read_until(b'\n', &mut line).ok()?;
        if n == 0 || !line.ends_with(b"\r\n") {
            return None;
        }
        self.rx += n as i64;
        line.truncate(line.len() - 2);
        Some(line)
    }

    /// redis_sock_auth_cmd(): AUTH with the kept credentials (none without a password)
    fn auth_command(&self) -> Option<Vec<u8>> {
        let a = self.auth.as_ref()?;
        let mut args = vec![arg("AUTH")];
        match a {
            Zval::Arr(x) => args.extend(x.values().map(|v| v.to_bytes())),
            v => args.push(v.to_bytes()),
        }
        Some(command(&args))
    }

    /// redis_sock_auth(): AUTH with the kept credentials must answer +OK; the reply line otherwise
    fn sock_auth(&mut self) -> Res<Result<(), Vec<u8>>> {
        let Some(cmd) = self.auth_command() else { return Ok(Ok(())) };
        self.send(&cmd)?;
        let line = self.gets()?;
        if line.first() != Some(&b'+') {
            return Ok(Err(line.get(1..).unwrap_or_default().to_vec()));
        }
        Ok(Ok(()))
    }

    /// reselect_db(): SELECT of the kept database must answer +OK
    fn reselect_db(&mut self) -> Res<bool> {
        self.send(&command(&[arg("SELECT"), arg(self.dbnum.to_string())]))?;
        Ok(self.gets()?.starts_with(b"+OK"))
    }

    /// redis_sock_server_open() on a connected socket: AUTH with the kept credentials and SELECT of
    /// the database; the error text when AUTH fails
    pub(crate) fn prepare(&mut self) -> Res<Result<(), Vec<u8>>> {
        if self.status == Status::Ready {
            return Ok(Ok(()));
        }
        if self.status == Status::Connected {
            if let Err(e) = self.sock_auth()? {
                return Ok(Err(e));
            }
            self.status = Status::Authenticated;
        }
        if self.dbnum != 0 && !self.reselect_db()? {
            return Ok(Err(vec![]));
        }
        self.status = Status::Ready;
        Ok(Ok(()))
    }

    /// redis_sock_disconnect(): a pconnect() stream goes back to its pool (closed when forced or
    /// outside ATOMIC mode, and then the reply callbacks are freed), a persistent stream without
    /// pooling stays open for its id unless forced; status DISCONNECTED
    pub(crate) fn disconnect(&mut self, force: bool, reset_mode: bool) {
        if let Some(r) = self.conn.take() {
            if self.persistent {
                let pooled = pool::ini_int("redis.pconnect.pooling_enabled") != 0;
                if force || self.mode != ATOMIC {
                    if pooled {
                        pool::pools().entry(self.pool_id()).or_default().nb_active -= 1;
                    } else {
                        let key = self.persistent_key();
                        if let Some(s) = pool::persistent_list().remove(&key) {
                            s.shutdown();
                        }
                    }
                    drop(r);
                    self.callbacks.clear();
                } else if pooled {
                    pool::pools().entry(self.pool_id()).or_default().list.push_front(r);
                }
            }
        }
        if reset_mode {
            self.mode = ATOMIC;
        }
        self.status = Status::Disconnected;
        self.watching = false;
    }

    /// redis_check_eof(): before a write (with retries) and a read (`no_retry`), a stream the server
    /// closed is connected again up to OPT_MAX_RETRIES times, the backoff's delay before each attempt,
    /// then AUTH and SELECT; not in MULTI mode or while watching. A failure closes the stream, the
    /// status is FAILED and the RedisException says why.
    pub(crate) fn check_eof(&mut self, no_retry: bool, no_throw: bool) -> Res<bool> {
        let eof = match &self.conn {
            Some(r) if self.status != Status::Failed => pool::stream_eof(r),
            _ => {
                if !no_throw {
                    return Err(Exception::redis("Connection closed"));
                }
                return Ok(false);
            }
        };
        if !eof {
            return Ok(true);
        }
        let mut errmsg = "Connection lost";
        if self.mode & MULTI != 0 || self.watching {
            errmsg = "Connection lost and socket is in MULTI/watching mode";
        } else {
            self.backoff.reset();
            let mut i = 0;
            while !no_retry && i < self.max_retries {
                if self.conn.is_some() {
                    self.disconnect(true, false);
                }
                let delay = self.backoff.compute(i as u32);
                if delay != 0 {
                    std::thread::sleep(Duration::from_micros(delay));
                }
                i += 1;
                if self.sock_connect().is_ok() && self.conn.as_ref().is_some_and(|r| !pool::stream_eof(r)) {
                    if self.sock_auth()?.is_err() {
                        errmsg = "AUTH failed while reconnecting";
                        break;
                    }
                    self.status = Status::Authenticated;
                    if self.dbnum != 0 && !self.reselect_db()? {
                        errmsg = "SELECT failed while reconnecting";
                        break;
                    }
                    self.status = Status::Ready;
                    return Ok(true);
                }
            }
        }
        self.disconnect(true, true);
        self.status = Status::Failed;
        if !no_throw {
            return Err(Exception::redis(errmsg));
        }
        Ok(false)
    }

    fn open_stream(&mut self) -> Result<Stream, String> {
        let host = self.host.clone();
        let port = self.port;
        let to = |t: f64| (t > 0.0).then(|| Duration::from_secs_f64(t));
        let read_to = to(self.read_timeout);
        let stream = if host.starts_with('/') || host.starts_with("unix://") {
            let path = host.strip_prefix("unix://").unwrap_or(&host);
            let s = UnixStream::connect(path).map_err(|e| connect_error(&e))?;
            Stream::Unix(s)
        } else {
            let tls = host.starts_with("tls://") || host.starts_with("ssl://") || (self.ssl.is_some() && !host.starts_with("tcp://"));
            let h = host.strip_prefix("tcp://").or_else(|| host.strip_prefix("tls://")).or_else(|| host.strip_prefix("ssl://")).unwrap_or(&host);
            let h = h.trim_start_matches('[').trim_end_matches(']');
            let addrs: Vec<_> = (h, port).to_socket_addrs().map_err(|_| format!("php_network_getaddresses: getaddrinfo for {h} failed: nodename nor servname provided, or not known"))?.collect();
            let mut last = Err(std::io::Error::other("no address"));
            for a in addrs {
                last = match to(self.timeout) {
                    Some(t) => TcpStream::connect_timeout(&a, t),
                    None => TcpStream::connect(a),
                };
                if last.is_ok() {
                    break;
                }
            }
            let s = last.map_err(|e| connect_error(&e))?;
            let _ = s.set_nodelay(true);
            if tls {
                // the handshake within the connect timeout
                let _ = s.set_read_timeout(to(self.timeout));
                let empty = vec![];
                let t = crate::tls::connect(s, h, self.ssl.as_ref().unwrap_or(&empty))?;
                Stream::Tls(Box::new(t))
            } else {
                Stream::Tcp(s)
            }
        };
        stream.set_read_timeout(read_to);
        Ok(stream)
    }

    /// isConnected()
    pub fn is_connected(&self) -> bool {
        self.conn.is_some()
    }

    /// getLastError()
    pub fn get_last_error(&self) -> Option<String> {
        self.last_error.as_ref().map(|e| String::from_utf8_lossy(e).into_owned())
    }

    /// the socket for a command: connected again after close() or a lost connection (as
    /// redis_sock_get() does); Err is "Redis server … went away"
    /// redis_sock_get(): the socket ready for a command: (re)connected if needed, then AUTH and
    /// SELECT; a \Redis never connected tries phpredis' default 127.0.0.1:6379
    pub(crate) fn ensure_connected(&mut self) -> Res<()> {
        if self.freed {
            return Err(Exception::redis("Redis server went away"));
        }
        if self.status == Status::Failed {
            return Err(Exception::redis(format!("Redis server {}:{} went away", self.host, self.port)));
        }
        if self.conn.is_none() {
            if !self.has_sock {
                self.host = "127.0.0.1".into();
                self.port = 6379;
            }
            if let Err(e) = self.open_socket() {
                self.last_error = Some(e.message.into_bytes());
                if !self.has_sock {
                    self.host = String::new();
                    self.port = 0;
                }
                return Err(Exception::redis(format!("Redis server {}:{} went away", if self.has_sock { self.host.as_str() } else { "127.0.0.1" }, if self.has_sock { self.port } else { 6379 })));
            }
            self.has_sock = true;
        }
        // a failed redis_sock_server_open() (also after an exception inside it) throws "went away"
        match self.prepare() {
            Ok(Ok(())) => Ok(()),
            _ => Err(Exception::redis(format!("Redis server {}:{} went away", self.host, self.port))),
        }
    }

    /// redis_sock_write(): redis_check_eof() (a lost connection is connected again) and the bytes
    pub(crate) fn send(&mut self, bytes: &[u8]) -> Res<()> {
        let host = format!("{}:{}", self.host, self.port);
        if self.conn.is_none() {
            return Err(Exception::redis("Redis server went away"));
        }
        self.check_eof(false, false)?;
        let r = self.conn.as_mut().ok_or_else(|| Exception::redis("Redis server went away"))?;
        if r.get_mut().write_all(bytes).and_then(|_| r.get_mut().flush()).is_err() {
            self.disconnect(true, false);
            return Err(Exception::redis(format!("write error on connection to {host}")));
        }
        self.tx += bytes.len() as i64;
        Ok(())
    }

    /// a failed read of redis_sock_gets(): the stream is closed (redis_sock_disconnect(force, reset mode))
    fn read_error(&mut self) -> Exception {
        self.disconnect(true, true);
        Exception::redis(format!("read error on connection to {}:{}", self.host, self.port))
    }

    // ---- the reading primitives of library.c ----

    /// redis_sock_gets(): a line without its CRLF
    pub(crate) fn gets(&mut self) -> Res<Vec<u8>> {
        if let Some(line) = self.pushback.take() {
            return Ok(line);
        }
        if self.conn.is_some() {
            self.check_eof(true, false)?;
        }
        let mut line = vec![];
        let n = match self.conn.as_mut() {
            Some(r) => r.read_until(b'\n', &mut line),
            None => return Err(Exception::redis("Redis server went away")),
        };
        match n {
            Ok(0) | Err(_) => return Err(self.read_error()),
            Ok(n) => self.rx += n as i64,
        }
        if !line.ends_with(b"\n") {
            return Err(self.read_error());
        }
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Ok(line)
    }

    /// redis_sock_read_bulk_reply(): the payload of a bulk of `n` bytes (None for -1)
    pub(crate) fn read_bulk(&mut self, n: i64) -> Res<Option<Vec<u8>>> {
        if n < 0 {
            return Ok(None);
        }
        if self.conn.is_some() {
            self.check_eof(true, false)?;
        }
        let mut b = vec![0u8; n as usize + 2];
        let ok = match self.conn.as_mut() {
            Some(r) => r.read_exact(&mut b).is_ok(),
            None => false,
        };
        if !ok {
            return Err(self.read_error());
        }
        self.rx += b.len() as i64;
        b.truncate(n as usize);
        Ok(Some(b))
    }

    /// redis_sock_set_err()
    pub(crate) fn set_err(&mut self, e: &[u8]) {
        self.last_error = Some(e.to_vec());
    }

    /// redis_error_throw(): the errors that are a RedisException (all but "ERR …" other than "ERR AUTH",
    /// NOSCRIPT, NOQUORUM, NOGOODSLAVE, WRONGTYPE, BUSYGROUP and NOGROUP)
    pub(crate) fn error_throw(&self) -> Res<()> {
        let Some(e) = &self.last_error else { return Ok(()) };
        if e.starts_with(b"ERR") && !e.starts_with(b"ERR AUTH") {
            return Ok(());
        }
        for p in [&b"NOSCRIPT"[..], b"NOQUORUM", b"NOGOODSLAVE", b"WRONGTYPE", b"BUSYGROUP", b"NOGROUP"] {
            if e.starts_with(p) {
                return Ok(());
            }
        }
        Err(Exception::redis(cstr(e)))
    }

    /// redis_sock_read(): a status or integer line as is ("+OK", ":1"), a bulk's payload, None for a nil
    /// or an error (kept with the trailing NUL phpredis copies)
    pub(crate) fn sock_read(&mut self) -> Res<Option<Vec<u8>>> {
        let line = self.gets()?;
        match line.first() {
            Some(b'-') => {
                let mut e = line[1..].to_vec();
                e.push(0);
                self.set_err(&e);
                self.error_throw()?;
                Ok(None)
            }
            Some(b'$') => {
                let n = atol(&line[1..]);
                self.read_bulk(n)
            }
            Some(b'*') if line[1..].starts_with(b"-1") => Ok(None),
            Some(b'*' | b'+' | b':') if line.len() > 1 => Ok(Some(line)),
            c => Err(Exception::redis(format!("protocol error, got '{}' as reply type byte\n", c.map(|c| *c as char).unwrap_or('\0')))),
        }
    }

    /// redis_read_reply_type(): the type byte and, for integers, bulks and multi-bulks, the number
    pub(crate) fn read_reply_type(&mut self) -> Res<(u8, i64)> {
        if let Some(line) = self.pushback.take() {
            let c = line.first().copied().unwrap_or(0);
            if matches!(c, b':' | b'$' | b'*') {
                return Ok((c, atol(&line[1..])));
            }
            self.pushback = Some(line.get(1..).unwrap_or_default().to_vec());
            return Ok((c, 0));
        }
        if self.conn.is_some() {
            self.check_eof(true, false)?;
        }
        let mut c = [0u8; 1];
        let ok = match self.conn.as_mut() {
            Some(r) => r.read_exact(&mut c).is_ok(),
            None => false,
        };
        if !ok {
            self.conn = None;
            self.status = Status::Disconnected;
            return Err(Exception::redis("socket error on read socket"));
        }
        self.rx += 1;
        if matches!(c[0], b':' | b'$' | b'*') {
            let line = self.gets()?;
            return Ok((c[0], atol(&line)));
        }
        Ok((c[0], 0))
    }

    /// redis_read_variant_reply(): every reply type, recursively
    pub(crate) fn read_variant(&mut self, literal: bool) -> Res<Zval> {
        let line = self.gets()?;
        self.variant_of(&line, literal, true)
    }

    pub(crate) fn variant_of(&mut self, line: &[u8], literal: bool, top: bool) -> Res<Zval> {
        let rest = line.get(1..).unwrap_or_default();
        match line.first() {
            Some(b'-') => {
                self.set_err(rest);
                self.error_throw()?;
                Ok(Zval::Bool(false))
            }
            Some(b'+') => Ok(if literal { Zval::str(rest) } else { Zval::Bool(true) }),
            Some(b':') => Ok(Zval::Long(atol(rest))),
            Some(b'$') => Ok(match self.read_bulk(atol(rest))? {
                Some(b) => Zval::Str(b),
                None => Zval::Bool(false),
            }),
            Some(b'*') => {
                let n = atol(rest);
                if n < 0 {
                    return Ok(if self.null_mbulk_as_null && top { Zval::Null } else { Zval::Arr(PhpArray::new()) });
                }
                let mut a = PhpArray::new();
                for _ in 0..n {
                    let l = self.gets()?;
                    a.push(self.variant_of(&l, literal, false)?);
                }
                Ok(Zval::Arr(a))
            }
            c => Err(Exception::redis(format!("protocol error, got '{}' as reply type byte\n", c.map(|c| *c as char).unwrap_or('\0')))),
        }
    }

    /// the header of a multi-bulk reply: Some(count) (-1 for nil), None (false) for another reply; an
    /// error reply is kept as the last error
    pub(crate) fn mbulk_header(&mut self) -> Res<Option<i64>> {
        let line = self.gets()?;
        match line.first() {
            Some(b'*') => Ok(Some(atol(&line[1..]))),
            Some(b'-') => {
                self.set_err(&line[1..]);
                self.error_throw()?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// the value of an empty (nil) multi-bulk: [] or null with OPT_NULL_MULTIBULK_AS_NULL
    pub(crate) fn nil_mbulk(&self) -> Zval {
        if self.null_mbulk_as_null { Zval::Null } else { Zval::Arr(PhpArray::new()) }
    }

    /// redis_mbulk_reply_loop(): `n` items as sock_read() reads them, unserialized or not, false for nil
    pub(crate) fn mbulk_items(&mut self, n: i64, unpack: bool) -> Res<Vec<Zval>> {
        let mut out = vec![];
        for _ in 0..n.max(0) {
            out.push(match self.sock_read()? {
                Some(b) if unpack => self.unpack(&b),
                Some(b) => Zval::Str(b),
                None => Zval::Bool(false),
            });
        }
        Ok(out)
    }

    // ---- values ----

    /// redis_key_prefix()
    pub(crate) fn key(&self, k: &[u8]) -> Vec<u8> {
        match &self.prefix {
            Some(p) => [p.as_slice(), k].concat(),
            None => k.to_vec(),
        }
    }

    /// redis_serialize()
    pub(crate) fn serialize(&mut self, v: &Zval) -> Vec<u8> {
        match self.serializer {
            SERIALIZER_PHP => serial::php_serialize(v),
            SERIALIZER_IGBINARY => serial::igbinary_serialize(v),
            SERIALIZER_JSON => serial::json_encode(v).unwrap_or_default(),
            _ => match v {
                Zval::Arr(_) => b"Array".to_vec(),
                Zval::Object(_) => b"Object".to_vec(),
                v => v.to_bytes(),
            },
        }
    }

    /// redis_pack(): serialized (no compression is compiled into the reference build)
    pub(crate) fn pack(&mut self, v: &Zval) -> Vec<u8> {
        self.serialize(v)
    }

    /// redis_unserialize(): None where the serializer fails (or there is none)
    pub(crate) fn unserialize(&self, b: &[u8]) -> Option<Zval> {
        match self.serializer {
            SERIALIZER_PHP => serial::php_unserialize(b),
            SERIALIZER_IGBINARY => {
                if b.len() < 5 || !(b.starts_with(b"\x00\x00\x00\x01") || b.starts_with(b"\x00\x00\x00\x02")) {
                    return None;
                }
                serial::igbinary_unserialize(b)
            }
            SERIALIZER_JSON => serial::json_decode(b),
            _ => None,
        }
    }

    /// redis_unpack(): the unserialized value, or the string as is
    pub(crate) fn unpack(&self, b: &[u8]) -> Zval {
        self.unserialize(b).unwrap_or_else(|| Zval::str(b))
    }

    // ---- the typed API of the cache adapters ----

    /// getOption($option) as text (None: null / unknown)
    pub fn get_option(&self, option: i64) -> Option<String> {
        match option {
            OPT_PREFIX => self.prefix.as_ref().map(|p| String::from_utf8_lossy(p).into_owned()),
            OPT_SERIALIZER => Some(self.serializer.to_string()),
            OPT_SCAN => Some(self.scan.to_string()),
            OPT_TCP_KEEPALIVE => Some(self.tcp_keepalive.to_string()),
            OPT_COMPRESSION => Some("0".into()),
            o => self.options.get(&o).map(|v| v.to_string()),
        }
    }

    /// setOption($option, $value) with a text value
    pub fn set_option(&mut self, option: i64, value: &str) -> bool {
        let v = match value.parse::<i64>() {
            Ok(i) if option != OPT_PREFIX => Zval::Long(i),
            _ => Zval::str(value),
        };
        let ok = self.set_option_zval(option, &v);
        if ok {
            self.options.insert(option, value.parse().unwrap_or(0));
        }
        ok
    }

    fn read_reply(&mut self) -> Result<Reply, String> {
        let lost = format!("read error on connection to {}:{}", self.host, self.port);
        let r = self.conn.as_mut().ok_or("Redis server went away")?;
        let reply = read_reply(r).map_err(|_| lost.clone());
        if reply.is_err() {
            self.disconnect(true, true);
        }
        reply
    }

    /// a command (queued in a pipeline: Reply::Status("QUEUED")); Err is the RedisException
    pub fn call(&mut self, args: Vec<Vec<u8>>) -> Result<Reply, String> {
        if let Some(p) = &mut self.pipeline {
            p.push(args);
            return Ok(Reply::Status("QUEUED".into()));
        }
        self.ensure_connected().map_err(|e| e.message)?;
        self.send(&command(&args)).map_err(|e| e.message)?;
        let reply = self.read_reply()?;
        if let Reply::Error(e) = &reply {
            self.last_error = Some(e.clone().into_bytes());
        }
        Ok(reply)
    }

    /// multi(Redis::PIPELINE) of the typed API
    pub fn multi_pipeline(&mut self) {
        self.pipeline = Some(vec![]);
    }

    /// exec() of the typed API's pipeline: the replies
    pub fn exec(&mut self) -> Result<Vec<Reply>, String> {
        let cmds = self.pipeline.take().unwrap_or_default();
        self.ensure_connected().map_err(|e| e.message)?;
        let mut req = vec![];
        for c in &cmds {
            req.extend_from_slice(&command(c));
        }
        self.send(&req).map_err(|e| e.message)?;
        let mut out = vec![];
        for _ in &cmds {
            let reply = self.read_reply()?;
            if let Reply::Error(e) = &reply {
                self.last_error = Some(e.clone().into_bytes());
            }
            out.push(reply);
        }
        Ok(out)
    }

    /// the host connected to (without a scheme) and the port
    pub fn host_port(&self) -> (String, u16) {
        (self.host.clone(), self.port)
    }

    /// _prefix($key)
    pub fn prefix_key(&self, k: &str) -> String {
        String::from_utf8_lossy(&self.key(k.as_bytes())).into_owned()
    }

    /// auth($auth)
    pub fn auth(&mut self, auth: &Auth) -> Result<bool, String> {
        let args = match auth {
            Auth::Password(p) => vec![arg("AUTH"), arg(p)],
            Auth::Acl(u, p) => vec![arg("AUTH"), arg(u), arg(p)],
        };
        Ok(self.call(args)?.as_bool())
    }

    /// select($db)
    pub fn select(&mut self, db: i64) -> Result<bool, String> {
        let ok = self.call(vec![arg("SELECT"), arg(db.to_string())])?.as_bool();
        if ok {
            self.dbnum = db;
        }
        Ok(ok)
    }

    /// mget($keys): false (None) for a missing key
    pub fn mget(&mut self, keys: &[String]) -> Result<Option<Vec<Option<Vec<u8>>>>, String> {
        let mut args = vec![arg("MGET")];
        args.extend(keys.iter().map(|k| self.key(k.as_bytes())));
        Ok(match self.call(args)? {
            Reply::Array(Some(items)) => Some(items.into_iter().map(|i| if let Reply::Bulk(b) = i { b } else { None }).collect()),
            _ => None,
        })
    }

    /// exists($key)
    pub fn exists(&mut self, key: &str) -> Result<i64, String> {
        let k = self.key(key.as_bytes());
        Ok(match self.call(vec![arg("EXISTS"), k])? {
            Reply::Int(i) => i,
            _ => 0,
        })
    }

    fn del_like(&mut self, cmd: &str, keys: &[String]) -> Result<Option<i64>, String> {
        let mut args = vec![arg(cmd)];
        args.extend(keys.iter().map(|k| self.key(k.as_bytes())));
        Ok(match self.call(args)? {
            Reply::Int(i) => Some(i),
            _ => None,
        })
    }

    /// unlink($keys): None is false
    pub fn unlink(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like("UNLINK", keys)
    }

    /// del($keys): None is false
    pub fn del(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like("DEL", keys)
    }

    /// scan(&$cursor, $pattern, $count): the keys (None: false); the cursor is 0 at the end
    pub fn scan(&mut self, cursor: &mut Option<String>, pattern: &str, count: i64) -> Result<Option<Vec<String>>, String> {
        if cursor.as_deref() == Some("0") {
            return Ok(None);
        }
        let c = cursor.clone().unwrap_or_else(|| "0".into());
        let reply = self.call(vec![arg("SCAN"), arg(c), arg("MATCH"), arg(pattern), arg("COUNT"), arg(count.to_string())])?;
        let Reply::Array(Some(mut parts)) = reply else {
            return Ok(None);
        };
        if parts.len() != 2 {
            return Ok(None);
        }
        let keys = parts.pop().unwrap();
        if let Reply::Bulk(Some(c)) = parts.pop().unwrap() {
            *cursor = Some(String::from_utf8_lossy(&c).into_owned());
        }
        let Reply::Array(Some(keys)) = keys else {
            return Ok(None);
        };
        Ok(Some(keys.into_iter().filter_map(|k| if let Reply::Bulk(Some(k)) = k { Some(String::from_utf8_lossy(&k).into_owned()) } else { None }).collect()))
    }

    /// flushDb()
    pub fn flush_db(&mut self) -> Result<bool, String> {
        Ok(self.call(vec![arg("FLUSHDB")])?.as_bool())
    }

    /// info($section): the "key:value" lines
    pub fn info(&mut self, section: &str) -> Result<Option<HashMap<String, String>>, String> {
        Ok(match self.call(vec![arg("INFO"), arg(section)])? {
            Reply::Bulk(Some(b)) => Some(
                String::from_utf8_lossy(&b)
                    .lines()
                    .filter(|l| !l.starts_with('#'))
                    .filter_map(|l| l.split_once(':').map(|(k, v)| (k.to_string(), v.trim().to_string())))
                    .collect(),
            ),
            _ => None,
        })
    }

    /// set($key, $value)
    pub fn set(&mut self, key: &str, value: &[u8]) -> Result<Reply, String> {
        let k = self.key(key.as_bytes());
        self.call(vec![arg("SET"), k, value.to_vec()])
    }

    /// setEx($key, $ttl, $value)
    pub fn set_ex(&mut self, key: &str, ttl: i64, value: &[u8]) -> Result<Reply, String> {
        let k = self.key(key.as_bytes());
        self.call(vec![arg("SETEX"), k, arg(ttl.to_string()), value.to_vec()])
    }
}

/// a C string's text: up to the first NUL
pub(crate) fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// the score decoding of array_zip_values_and_scores()
pub(crate) fn decode_score(v: &Zval, how: Decode) -> Zval {
    match how {
        Decode::Double => Zval::Double(atof(&v.to_bytes())),
        Decode::Int => {
            let b = v.to_bytes();
            Zval::Long(atol(b.get(1..).unwrap_or_default()))
        }
        _ => v.clone(),
    }
}

fn read_line(r: &mut impl BufRead) -> std::io::Result<String> {
    let mut line = vec![];
    if r.read_until(b'\n', &mut line)? == 0 {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    Ok(String::from_utf8_lossy(&line).into_owned())
}

fn read_reply(r: &mut impl BufRead) -> std::io::Result<Reply> {
    let line = read_line(r)?;
    let bad = || std::io::Error::from(std::io::ErrorKind::InvalidData);
    let (t, rest) = line.split_at(1.min(line.len()));
    Ok(match t {
        "+" => Reply::Status(rest.to_string()),
        "-" => Reply::Error(rest.to_string()),
        ":" => Reply::Int(rest.parse().map_err(|_| bad())?),
        "$" => {
            let n: i64 = rest.parse().map_err(|_| bad())?;
            if n < 0 {
                Reply::Bulk(None)
            } else {
                let mut b = vec![0u8; n as usize + 2];
                r.read_exact(&mut b)?;
                b.truncate(n as usize);
                Reply::Bulk(Some(b))
            }
        }
        "*" => {
            let n: i64 = rest.parse().map_err(|_| bad())?;
            if n < 0 {
                Reply::Array(None)
            } else {
                let mut items = vec![];
                for _ in 0..n {
                    items.push(read_reply(r)?);
                }
                Reply::Array(Some(items))
            }
        }
        _ => return Err(bad()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        let mut r = std::io::Cursor::new(b"*3\r\n$1\r\na\r\n$-1\r\n:5\r\n+OK\r\n-ERR x\r\n".to_vec());
        assert_eq!(read_reply(&mut r).unwrap(), Reply::Array(Some(vec![Reply::Bulk(Some(b"a".to_vec())), Reply::Bulk(None), Reply::Int(5)])));
        assert!(read_reply(&mut r).unwrap().as_bool());
        assert_eq!(read_reply(&mut r).unwrap(), Reply::Error("ERR x".into()));
        assert_eq!(command(&[arg("GET"), arg("k")]), b"*2\r\n$3\r\nGET\r\n$1\r\nk\r\n");
    }

    #[test]
    fn refused() {
        let mut r = Redis::new();
        assert_eq!(r.connect("127.0.0.1", 1, 1.0, 0.0, None), Err("Connection refused".into()));
        assert!(!r.is_connected());
    }
}
