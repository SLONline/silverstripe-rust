//! `\Redis` (phpredis)

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Redis::OPT_PREFIX / OPT_SCAN / OPT_TCP_KEEPALIVE / SCAN_PREFIX / PIPELINE
pub const OPT_PREFIX: i64 = 2;
pub const OPT_SCAN: i64 = 4;
pub const OPT_TCP_KEEPALIVE: i64 = 6;
pub const SCAN_PREFIX: i64 = 2;
pub const PIPELINE: i64 = 2;

/// a RESP2 reply
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Status(String),
    Error(String),
    Int(i64),
    Bulk(Option<Vec<u8>>),
    Array(Option<Vec<Reply>>),
}

impl Reply {
    /// phpredis' boolean reply: +OK (or any status) is true, an error false
    pub fn as_bool(&self) -> bool {
        matches!(self, Reply::Status(_)) || matches!(self, Reply::Int(i) if *i != 0)
    }
}

enum Stream {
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

/// the auth of connect()'s context, or of auth(): a password or [user, password]
#[derive(Clone, Debug, PartialEq)]
pub enum Auth {
    Password(String),
    Acl(String, String),
}

/// \Redis
#[derive(Default)]
pub struct Redis {
    conn: Option<BufReader<Stream>>,
    host: String,
    port: u16,
    last_error: Option<String>,
    pipeline: Option<Vec<Vec<Vec<u8>>>>,
    options: HashMap<i64, i64>,
    prefix: String,
}

fn command(args: &[Vec<u8>]) -> Vec<u8> {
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

impl Redis {
    pub fn new() -> Redis {
        Redis::default()
    }

    /// connect($host, $port, $timeout, $persistent_id, $retry_interval, $read_timeout, ['auth' => …]):
    /// Err is the RedisException
    pub fn connect(&mut self, host: &str, port: u16, timeout: f64, read_timeout: f64, auth: Option<&Auth>) -> Result<bool, String> {
        self.connect_with(host, port, timeout, read_timeout, auth, None)
    }

    /// connect() with the context `['auth' => …, 'stream' => $ssl]`: a `tls://` host (or any host with a
    /// stream context, as phpredis picks the "ssl" scheme then) is connected over TLS
    pub fn connect_with(&mut self, host: &str, port: u16, timeout: f64, read_timeout: f64, auth: Option<&Auth>, ssl: Option<&crate::tls::SslOptions>) -> Result<bool, String> {
        self.conn = None;
        self.host = host.to_string();
        self.port = port;
        let to = |t: f64| (t > 0.0).then(|| Duration::from_secs_f64(t));
        let stream = if host.starts_with('/') {
            let s = UnixStream::connect(host).map_err(|e| connect_error(&e))?;
            let _ = s.set_read_timeout(to(read_timeout));
            Stream::Unix(s)
        } else {
            let tls = host.starts_with("tls://") || host.starts_with("ssl://") || (ssl.is_some() && !host.starts_with("tcp://"));
            let host = host.strip_prefix("tcp://").or_else(|| host.strip_prefix("tls://")).or_else(|| host.strip_prefix("ssl://")).unwrap_or(host);
            let host = host.trim_start_matches('[').trim_end_matches(']');
            let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(|_| format!("php_network_getaddresses: getaddrinfo for {host} failed: nodename nor servname provided, or not known"))?.collect();
            let mut last = Err(std::io::Error::other("no address"));
            for a in addrs {
                last = match to(timeout) {
                    Some(t) => TcpStream::connect_timeout(&a, t),
                    None => TcpStream::connect(a),
                };
                if last.is_ok() {
                    break;
                }
            }
            let s = last.map_err(|e| connect_error(&e))?;
            let _ = s.set_nodelay(true);
            let _ = s.set_read_timeout(to(read_timeout));
            if tls {
                // the handshake within the connect timeout
                let _ = s.set_read_timeout(to(timeout));
                let empty = vec![];
                let t = crate::tls::connect(s, host, ssl.unwrap_or(&empty))?;
                let _ = t.sock.set_read_timeout(to(read_timeout));
                Stream::Tls(Box::new(t))
            } else {
                Stream::Tcp(s)
            }
        };
        self.conn = Some(BufReader::new(stream));
        if let Some(a) = auth {
            if !self.auth(a)? {
                let e = self.last_error.clone().unwrap_or_default();
                self.conn = None;
                return Err(e);
            }
        }
        Ok(true)
    }

    /// isConnected()
    pub fn is_connected(&self) -> bool {
        self.conn.is_some()
    }

    /// getLastError()
    pub fn get_last_error(&self) -> Option<String> {
        self.last_error.clone()
    }

    /// getOption($option)
    pub fn get_option(&self, option: i64) -> Option<String> {
        match option {
            OPT_PREFIX => (!self.prefix.is_empty()).then(|| self.prefix.clone()),
            o => self.options.get(&o).map(|v| v.to_string()),
        }
    }

    /// setOption($option, $value)
    pub fn set_option(&mut self, option: i64, value: &str) -> bool {
        match option {
            OPT_PREFIX => self.prefix = value.to_string(),
            o => {
                self.options.insert(o, value.parse().unwrap_or(0));
            }
        }
        true
    }

    fn read_reply(&mut self) -> Result<Reply, String> {
        let lost = format!("read error on connection to {}:{}", self.host, self.port);
        let r = self.conn.as_mut().ok_or("Redis server went away")?;
        let reply = read_reply(r).map_err(|_| lost.clone());
        if reply.is_err() {
            self.conn = None;
        }
        reply
    }

    /// a command (queued in a pipeline: Reply::Status("QUEUED")); Err is the RedisException
    pub fn call(&mut self, args: Vec<Vec<u8>>) -> Result<Reply, String> {
        if let Some(p) = &mut self.pipeline {
            p.push(args);
            return Ok(Reply::Status("QUEUED".into()));
        }
        let host = format!("{}:{}", self.host, self.port);
        let r = self.conn.as_mut().ok_or("Redis server went away")?;
        if r.get_mut().write_all(&command(&args)).is_err() {
            self.conn = None;
            return Err(format!("write error on connection to {host}"));
        }
        let reply = self.read_reply()?;
        if let Reply::Error(e) = &reply {
            self.last_error = Some(e.clone());
        }
        Ok(reply)
    }

    /// multi(Redis::PIPELINE)
    pub fn multi_pipeline(&mut self) {
        self.pipeline = Some(vec![]);
    }

    /// exec() of a pipeline: the replies
    pub fn exec(&mut self) -> Result<Vec<Reply>, String> {
        let cmds = self.pipeline.take().unwrap_or_default();
        let host = format!("{}:{}", self.host, self.port);
        let r = self.conn.as_mut().ok_or("Redis server went away")?;
        let mut req = vec![];
        for c in &cmds {
            req.extend_from_slice(&command(c));
        }
        if r.get_mut().write_all(&req).is_err() {
            self.conn = None;
            return Err(format!("write error on connection to {host}"));
        }
        let mut out = vec![];
        for _ in &cmds {
            let reply = self.read_reply()?;
            if let Reply::Error(e) = &reply {
                self.last_error = Some(e.clone());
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
        format!("{}{k}", self.prefix)
    }

    fn key(&self, k: &str) -> Vec<u8> {
        format!("{}{k}", self.prefix).into_bytes()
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
        Ok(self.call(vec![arg("SELECT"), arg(db.to_string())])?.as_bool())
    }

    /// mget($keys): false (None) for a missing key
    pub fn mget(&mut self, keys: &[String]) -> Result<Option<Vec<Option<Vec<u8>>>>, String> {
        let mut args = vec![arg("MGET")];
        args.extend(keys.iter().map(|k| self.key(k)));
        Ok(match self.call(args)? {
            Reply::Array(Some(items)) => Some(items.into_iter().map(|i| if let Reply::Bulk(b) = i { b } else { None }).collect()),
            _ => None,
        })
    }

    /// exists($key)
    pub fn exists(&mut self, key: &str) -> Result<i64, String> {
        let k = self.key(key);
        Ok(match self.call(vec![arg("EXISTS"), k])? {
            Reply::Int(i) => i,
            _ => 0,
        })
    }

    fn del_like(&mut self, cmd: &str, keys: &[String]) -> Result<Option<i64>, String> {
        let mut args = vec![arg(cmd)];
        args.extend(keys.iter().map(|k| self.key(k)));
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
        let k = self.key(key);
        self.call(vec![arg("SET"), k, value.to_vec()])
    }

    /// setEx($key, $ttl, $value)
    pub fn set_ex(&mut self, key: &str, ttl: i64, value: &[u8]) -> Result<Reply, String> {
        let k = self.key(key);
        self.call(vec![arg("SETEX"), k, arg(ttl.to_string()), value.to_vec()])
    }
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
