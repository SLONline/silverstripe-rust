//! `\RedisArray` (phpredis 6.1, redis_array.c and redis_array_impl.c): client-side sharding over
//! several \Redis. A key goes to the node ra_find_node() picks: the CRC32 of the key (or of its
//! `{hash tag}`, the text between the first '{' and the next '}', even when empty) or the first bytes
//! of its `algorithm` digest, scaled to the number of nodes; with `consistent` the first of 160 MD5
//! points per host at or after that hash. [`RedisArray::call_method`] runs its methods over PHP values:
//! a method RedisArray does not have goes to the node of its first argument (`__call`,
//! ra_forward_call(), with the `index` set and the fallback to the `previous` ring); info, ping, keys,
//! flushdb … go to every node; mget / mset / del / unlink are split by node; multi() binds the calls to
//! one node until exec(); `_rehash()` moves the keys of the previous ring. The typed API (`new`,
//! `mget`, `del` …) serves the Rust callers (Symfony Cache).

use crate::methods::{check_args, write_back};
use crate::redis::{Auth, Exception, Redis, Res, MULTI, PIPELINE};
use crate::zval::{Key, PhpArray, Zval};

/// the options of `new RedisArray($hosts, $options)` Symfony passes
#[derive(Clone, Debug, Default)]
pub struct RedisArrayOptions {
    /// `connect_timeout`.
    pub connect_timeout: f64,
    /// `read_timeout`.
    pub read_timeout: f64,
    /// `auth`.
    pub auth: Option<Auth>,
    /// `lazy_connect`: connect to a node on its first use.
    pub lazy_connect: bool,
    /// `consistent`: consistent hashing.
    pub consistent: bool,
}

/// the set of the `index` option (ra_index_key())
const INDEX_KEY: &str = "__phpredis_array_index__";

/// the commands ra_is_write_cmd() does not count as writes (ra_init_function_table())
const PURE_CMDS: [&str; 32] = [
    "EXISTS", "GET", "GETBIT", "GETRANGE", "HEXISTS", "HGET", "HGETALL", "HKEYS", "HLEN", "HMGET", "HVALS", "LINDEX", "LLEN", "LRANGE", "OBJECT", "SCARD", "SDIFF", "SINTER", "SISMEMBER", "SMEMBERS", "SRANDMEMBER", "STRLEN", "SUNION", "TYPE", "ZCARD", "ZCOUNT", "ZRANGE", "ZRANK", "ZREVRANGE", "ZREVRANGEBYSCORE", "ZREVRANK", "ZSCORE",
];

/// \RedisArray
pub struct RedisArray {
    hosts: Vec<String>,
    nodes: Vec<Redis>,
    options: RedisArrayOptions,
    tcp_keepalive: Option<String>,
    /// the points of the consistent hashing: (value, node)
    continuum: Vec<(u32, usize)>,
    algorithm: Option<String>,
    index: bool,
    auto_rehash: bool,
    prev: Option<Box<RedisArray>>,
    /// the node of multi() until exec() / discard() (ra->z_multi_exec)
    multi: Option<usize>,
    /// the typed API connects the nodes itself (`new`); the PHP-value API made them with their sockets
    typed: bool,
    /// the warnings (E_WARNING) of the last call
    pub warnings: Vec<String>,
}

/// ra_extract_key(): the hash tag, or the key
fn extract_key(key: &[u8]) -> &[u8] {
    let Some(start) = key.iter().position(|c| *c == b'{') else {
        return key;
    };
    match key[start + 1..].iter().position(|c| *c == b'}') {
        Some(len) => &key[start + 1..start + 1 + len],
        None => key,
    }
}

/// "host:port" / "tls://host:port" / "/unix/path" → (host, port) as ra_load_hosts() splits them: at the
/// last ':', the port atoi() of the rest cast to short; -1 (0 here) for a path without a colon
fn split_host(h: &str) -> (String, u16) {
    match h.rfind(':') {
        Some(i) => (h[..i].to_string(), crate::zval::atol(h[i + 1..].as_bytes()) as i16 as u16),
        None if h.contains('/') => (h.to_string(), 0),
        None => (h.to_string(), 6379),
    }
}

/// ra_make_continuum(): 40 MD5 digests of "<host>-<j>" a host, 4 little-endian points each, sorted
fn continuum(hosts: &[String]) -> Vec<(u32, usize)> {
    use md5::{Digest, Md5};
    let mut c = vec![];
    for (i, h) in hosts.iter().enumerate() {
        for j in 0..40u32 {
            let d = Md5::digest(format!("{h}-{j}").as_bytes());
            for k in 0..4 {
                c.push((u32::from_le_bytes([d[k * 4], d[1 + k * 4], d[2 + k * 4], d[3 + k * 4]]), i));
            }
        }
    }
    c.sort_by_key(|p| p.0);
    c
}

/// the digest of `algorithm` (the hash extension's algorithms this port has), None for another name
fn digest(algorithm: &str, data: &[u8]) -> Option<Vec<u8>> {
    use sha2::Digest;
    Some(match algorithm.to_ascii_lowercase().as_str() {
        "md5" => <md5::Md5 as md5::Digest>::digest(data).to_vec(),
        "sha224" => sha2::Sha224::digest(data).to_vec(),
        "sha256" => sha2::Sha256::digest(data).to_vec(),
        "sha384" => sha2::Sha384::digest(data).to_vec(),
        "sha512" => sha2::Sha512::digest(data).to_vec(),
        "crc32b" => crc32fast::hash(data).to_be_bytes().to_vec(),
        _ => return None,
    })
}

/// call_user_function() of a \Redis method
fn call(node: &mut Redis, warnings: &mut Vec<String>, method: &str, args: Vec<Zval>) -> Res<Zval> {
    let mut args = args;
    let r = node.call_method(method, &mut args);
    warnings.append(&mut node.warnings);
    match r {
        Err(e) if e.class == "Error" && e.message.starts_with("Call to undefined method Redis::") => Err(Exception { class: "Error", message: format!("Invalid callback Redis::{method}, class Redis does not have a method \"{method}\"") }),
        r => r,
    }
}

fn fatal(m: &str) -> Exception {
    // E_ERROR: the PHP script ends here
    Exception { class: "E_ERROR", message: m.into() }
}

impl RedisArray {
    /// new RedisArray($hosts, $options) of the typed API: Err is the RedisArrayException / RedisException
    pub fn new(hosts: Vec<String>, options: RedisArrayOptions) -> Result<RedisArray, String> {
        if hosts.is_empty() {
            return Err("Invalid hosts array".into());
        }
        let nodes = hosts.iter().map(|_| Redis::new()).collect();
        let continuum = if options.consistent { continuum(&hosts) } else { vec![] };
        let mut ra = RedisArray { hosts, nodes, options, tcp_keepalive: None, continuum, algorithm: None, index: false, auto_rehash: false, prev: None, multi: None, typed: true, warnings: vec![] };
        if !ra.options.lazy_connect {
            for i in 0..ra.hosts.len() {
                // a node that can't be reached fails on its first command
                let _ = ra.node(i);
            }
        }
        Ok(ra)
    }

    /// `new RedisArray($name_or_hosts, $options)`: ra_make_array() (None when it fails: then every
    /// method returns false, as phpredis keeps the object without its array). A name is looked up in
    /// the redis.arrays.* ini settings, which this port does not keep.
    pub fn construct(hosts: &Zval, options: &Zval) -> Res<Option<RedisArray>> {
        let Zval::Arr(hosts) = hosts else {
            if matches!(hosts, Zval::Str(_)) {
                return Ok(None);
            }
            return Err(Exception { class: "TypeError", message: format!("RedisArray::__construct(): Argument #1 ($name_or_hosts) must be of type array|string, {} given", hosts.type_name()) });
        };
        let o = match options {
            Zval::Arr(o) => o.clone(),
            _ => PhpArray::new(),
        };
        let get = |k: &str| o.get_str(k).cloned();
        let truthy = |k: &str| get(k).is_some_and(|v| v.truthy());
        let prev = match get("previous") {
            Some(Zval::Arr(p)) if !p.is_empty() => Some(p),
            _ => None,
        };
        let auth = get("auth").filter(|a| matches!(a, Zval::Str(_) | Zval::Arr(_)));
        let algorithm = match get("algorithm") {
            Some(Zval::Str(a)) => Some(String::from_utf8_lossy(&a).into_owned()),
            _ => None,
        };
        let double = |k: &str| match get(k) {
            Some(v @ (Zval::Double(_) | Zval::Long(_) | Zval::Str(_))) => v.to_double(),
            _ => 0.0,
        };
        let retry = match get("retry_interval") {
            Some(v @ (Zval::Long(_) | Zval::Str(_))) => v.to_long(),
            _ => 0,
        };
        let settings = Settings {
            index: truthy("index"),
            pconnect: truthy("pconnect"),
            retry_interval: retry,
            lazy: truthy("lazy_connect"),
            connect_timeout: double("connect_timeout"),
            read_timeout: double("read_timeout"),
            consistent: truthy("consistent"),
            algorithm,
            auth,
        };
        let Some(mut ra) = RedisArray::make(hosts, prev.as_ref(), &settings) else { return Ok(None) };
        ra.auto_rehash = truthy("autorehash");
        if let Some(p) = &mut ra.prev {
            p.auto_rehash = ra.auto_rehash;
        }
        Ok(Some(ra))
    }

    /// ra_make_array() / ra_load_hosts(): a \Redis a host (connected unless lazy)
    fn make(hosts: &PhpArray, prev: Option<&PhpArray>, s: &Settings) -> Option<RedisArray> {
        if hosts.is_empty() {
            return None;
        }
        let mut names = vec![];
        let mut nodes = vec![];
        for h in hosts.values() {
            let Zval::Str(h) = h else { return None };
            let h = String::from_utf8_lossy(h).into_owned();
            let (host, port) = split_host(&h);
            let mut r = Redis::new();
            r.host = host;
            r.port = port;
            r.has_sock = true;
            r.timeout = s.connect_timeout;
            r.read_timeout = s.read_timeout;
            r.persistent = s.pconnect;
            r.retry_interval = (s.retry_interval as u64).wrapping_mul(1000);
            r.backoff = crate::pool::Backoff::new(r.retry_interval);
            r.auth = s.auth.clone();
            if !s.lazy && r.server_open().is_err() {
                return None;
            }
            names.push(h);
            nodes.push(r);
        }
        let prev = match prev {
            Some(p) => Some(Box::new(RedisArray::make(p, None, s)?)),
            None => None,
        };
        let continuum = if s.consistent { continuum(&names) } else { vec![] };
        Some(RedisArray {
            hosts: names,
            nodes,
            options: RedisArrayOptions { connect_timeout: s.connect_timeout, read_timeout: s.read_timeout, lazy_connect: s.lazy, consistent: s.consistent, auth: None },
            tcp_keepalive: None,
            continuum,
            algorithm: s.algorithm.clone(),
            index: s.index,
            auto_rehash: false,
            prev,
            multi: None,
            typed: false,
            warnings: vec![],
        })
    }

    /// ra_find_node(): the node of a key
    fn find_node(&self, key: &[u8]) -> usize {
        let out = extract_key(key);
        let ret: u64 = match self.algorithm.as_deref().and_then(|a| digest(a, out)) {
            Some(d) => {
                // memcpy() of the digest's first bytes into an unsigned long
                let mut b = [0u8; 8];
                let n = d.len().min(8);
                b[..n].copy_from_slice(&d[..n]);
                u64::from_le_bytes(b) % 0xffff_ffff
            }
            // the CRC32 without its final inversion
            None => (!crc32fast::hash(out)) as u64,
        };
        if !self.continuum.is_empty() {
            let i = self.continuum.partition_point(|p| (p.0 as u64) < ret);
            return self.continuum.get(i).unwrap_or(&self.continuum[0]).1;
        }
        (((ret ^ 0xffff_ffff) * self.hosts.len() as u64) / 0xffff_ffff) as usize
    }

    /// the index of the node of `key` (ra_find_node())
    pub fn target_index(&self, key: &str) -> usize {
        self.find_node(key.as_bytes())
    }

    /// _target($key)
    pub fn target(&self, key: &str) -> String {
        self.hosts[self.target_index(key)].clone()
    }

    /// _hosts()
    pub fn hosts(&self) -> &[String] {
        &self.hosts
    }

    /// _instance($host) by index: the \Redis of the node, connected on first use
    pub fn node(&mut self, i: usize) -> Result<&mut Redis, String> {
        if self.typed && !self.nodes[i].is_connected() {
            let (host, port) = split_host(&self.hosts[i]);
            let o = &self.options;
            self.nodes[i].connect(&host, port, o.connect_timeout, o.read_timeout, o.auth.as_ref())?;
            if let Some(k) = &self.tcp_keepalive {
                self.nodes[i].set_option(crate::redis::OPT_TCP_KEEPALIVE, k);
            }
        }
        Ok(&mut self.nodes[i])
    }

    /// _instance($host)
    pub fn instance(&mut self, host: &str) -> Option<Result<&mut Redis, String>> {
        let i = self.hosts.iter().position(|h| h == host)?;
        Some(self.node(i))
    }

    /// setOption($option, $value) on every node
    pub fn set_option(&mut self, option: i64, value: &str) -> bool {
        if option == crate::redis::OPT_TCP_KEEPALIVE {
            self.tcp_keepalive = Some(value.to_string());
        }
        for n in self.nodes.iter_mut() {
            n.set_option(option, value);
        }
        true
    }

    /// mget($keys): one MGET a node, the values back in the order of the keys; None is false
    pub fn mget(&mut self, keys: &[String]) -> Result<Option<Vec<Option<Vec<u8>>>>, String> {
        let targets: Vec<usize> = keys.iter().map(|k| self.target_index(k)).collect();
        let mut out: Vec<Option<Vec<u8>>> = vec![None; keys.len()];
        for n in 0..self.hosts.len() {
            let idx: Vec<usize> = (0..keys.len()).filter(|&i| targets[i] == n).collect();
            if idx.is_empty() {
                continue;
            }
            let node_keys: Vec<String> = idx.iter().map(|&i| keys[i].clone()).collect();
            let Some(values) = self.node(n)?.mget(&node_keys)? else {
                return Ok(None);
            };
            for (&i, v) in idx.iter().zip(values) {
                out[i] = v;
            }
        }
        Ok(Some(out))
    }

    fn del_like(&mut self, keys: &[String], unlink: bool) -> Result<Option<i64>, String> {
        let targets: Vec<usize> = keys.iter().map(|k| self.target_index(k)).collect();
        let mut total = 0;
        for n in 0..self.hosts.len() {
            let node_keys: Vec<String> = (0..keys.len()).filter(|&i| targets[i] == n).map(|i| keys[i].clone()).collect();
            if node_keys.is_empty() {
                continue;
            }
            let node = self.node(n)?;
            match if unlink { node.unlink(&node_keys)? } else { node.del(&node_keys)? } {
                Some(c) => total += c,
                None => return Ok(None),
            }
        }
        Ok(Some(total))
    }

    /// del($keys): the sum of the nodes' counts; None is false
    pub fn del(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like(keys, false)
    }

    /// unlink($keys)
    pub fn unlink(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like(keys, true)
    }

    /// exists($key): forwarded to the node of the key
    pub fn exists(&mut self, key: &str) -> Result<i64, String> {
        let i = self.target_index(key);
        self.node(i)?.exists(key)
    }

    // ---- the PHP-value API ----

    /// the warnings (E_WARNING) of the last call
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    fn node_call(&mut self, i: usize, method: &str, args: Vec<Zval>) -> Res<Zval> {
        call(&mut self.nodes[i], &mut self.warnings, method, args)
    }

    /// $ra->$name(...$args) on an array that ra_make_array() made (`array` None: every method of a
    /// failed constructor returns false)
    pub fn call_method_of(array: Option<&mut RedisArray>, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        // the methods whose zpp is looser than their signature: flushdb / flushall "|b", del / unlink "*"
        let lname = name.to_ascii_lowercase();
        let known = match lname.as_str() {
            "flushdb" | "flushall" if args.len() == 1 => check_args("RedisArray", name, &[]).map(|(s, mut a)| {
                a.v = vec![Zval::Bool(args[0].truthy())];
                a.argc = 1;
                (s, a)
            }),
            "del" | "unlink" if args.is_empty() => {
                return Ok(Zval::Bool(false));
            }
            _ => check_args("RedisArray", name, args),
        };
        let (sig, mut a) = match known {
            Ok(x) => x,
            // a method RedisArray does not have: __call($name, $args)
            Err(e) if e.class == "Error" && e.message.starts_with("Call to undefined method") => {
                let Some(ra) = array else { return Ok(Zval::Bool(false)) };
                ra.warnings.clear();
                return ra.forward_call(name, args.clone(), None);
            }
            Err(e) => return Err(e),
        };
        let Some(ra) = array else {
            return Ok(if sig.name == "__construct" { Zval::Null } else { Zval::Bool(false) });
        };
        ra.warnings.clear();
        let out = ra.dispatch(&sig.name, &mut a.v, a.argc);
        write_back(&sig, &a, args);
        out
    }

    /// $ra->$name(...$args)
    pub fn call_method(&mut self, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        RedisArray::call_method_of(Some(self), name, args)
    }

    fn dispatch(&mut self, name: &str, v: &mut [Zval], argc: usize) -> Res<Zval> {
        match name {
            "__call" => {
                let Zval::Arr(args) = &v[1] else { return Ok(Zval::Bool(false)) };
                let args: Vec<Zval> = args.values().cloned().collect();
                self.forward_call(&v[0].to_string_lossy(), args, None)
            }
            "__construct" => Ok(Zval::Null),
            "_hosts" => Ok(Zval::Arr(PhpArray::list(self.hosts.iter().map(Zval::str)))),
            "_target" => Ok(Zval::str(&self.hosts[self.find_node(&v[0].to_bytes())])),
            "_instance" => {
                let h = v[0].to_string_lossy();
                Ok(if self.hosts.contains(&h) { Zval::Object("Redis".into()) } else { Zval::Null })
            }
            "_function" | "_distributor" => Ok(Zval::Null),
            "_continuum" => {
                let mut out = PhpArray::new();
                for (value, index) in &self.continuum {
                    let mut p = PhpArray::new();
                    p.set_str(b"index", Zval::Long(*index as i64));
                    p.set_str(b"value", Zval::Long(*value as i64));
                    out.push(Zval::Arr(p));
                }
                Ok(Zval::Arr(out))
            }
            "_rehash" => {
                if !v[0].is_null() {
                    // a PHP callable: the Rust callers use rehash_with()
                    return Err(Exception { class: "TypeError", message: "RedisArray::_rehash(): a callable cannot be passed here".into() });
                }
                self.rehash_with(|_, _| ())?;
                Ok(Zval::Null)
            }
            "info" | "ping" | "save" | "bgsave" => self.distribute(name, vec![]),
            "flushdb" | "flushall" => {
                let async_ = argc > 0 && v[0].truthy();
                self.distribute(name, vec![Zval::Bool(async_)])
            }
            "keys" => self.distribute("KEYS", vec![v[0].clone()]),
            "getOption" => self.distribute("getOption", vec![v[0].clone()]),
            "setOption" => self.distribute("setOption", vec![v[0].clone(), v[1].clone()]),
            "select" => self.distribute("select", vec![v[0].clone()]),
            "mget" => self.mget_method(v, argc),
            "mset" => self.mset_method(v, argc),
            "del" | "unlink" => self.del_method(name, v, argc),
            "multi" => {
                let host = v[0].to_string_lossy();
                let Some(i) = self.hosts.iter().position(|h| *h == host) else { return Ok(Zval::Bool(false)) };
                let mode = if argc > 1 { v[1].to_long() } else { MULTI };
                if mode != MULTI && mode != PIPELINE {
                    return Ok(Zval::Bool(false));
                }
                self.multi = Some(i);
                self.node_call(i, "multi", vec![Zval::Long(mode)])?;
                Ok(Zval::Object("RedisArray".into()))
            }
            "exec" => {
                let Some(i) = self.multi.take() else { return Ok(Zval::Bool(false)) };
                let r = self.node_call(i, "exec", vec![])?;
                Ok(if matches!(r, Zval::Arr(_)) { r } else { Zval::Null })
            }
            "discard" => {
                let Some(i) = self.multi.take() else { return Ok(Zval::Bool(false)) };
                self.node_call(i, "discard", vec![])?;
                Ok(Zval::Null)
            }
            "unwatch" => {
                let Some(i) = self.multi else { return Ok(Zval::Bool(false)) };
                self.node_call(i, "unwatch", vec![])?;
                Ok(Zval::Null)
            }
            "scan" => {
                let host = v[1].to_string_lossy();
                let Some(i) = self.hosts.iter().position(|h| *h == host) else { return Ok(Zval::Bool(false)) };
                let mut args = vec![v[0].clone()];
                if argc > 2 {
                    args.push(v[2].clone());
                }
                if argc > 3 {
                    args.push(v[3].clone());
                }
                let r = self.nodes[i].call_method("scan", &mut args);
                self.warnings.append(&mut self.nodes[i].warnings);
                v[0] = args[0].clone();
                r
            }
            "hscan" | "sscan" | "zscan" => {
                let i = self.find_node(&v[0].to_bytes());
                let mut args = vec![v[0].clone(), v[1].clone()];
                if argc > 2 {
                    args.push(v[2].clone());
                }
                if argc > 3 {
                    args.push(v[3].clone());
                }
                let r = self.nodes[i].call_method(name, &mut args);
                self.warnings.append(&mut self.nodes[i].warnings);
                v[1] = args[1].clone();
                r
            }
            _ => Err(Exception { class: "Error", message: format!("Call to undefined method RedisArray::{name}()") }),
        }
    }

    /// multihost_distribute_call(): the method on every node, the results by host
    fn distribute(&mut self, method: &str, args: Vec<Zval>) -> Res<Zval> {
        let mut out = PhpArray::new();
        for i in 0..self.nodes.len() {
            let r = self.node_call(i, method, args.clone())?;
            out.set_str(self.hosts[i].clone().as_bytes(), r);
        }
        Ok(Zval::Arr(out))
    }

    /// RA_CALL_FAILED(): false, an empty array, or 0 from TYPE
    fn call_failed(r: &Zval, cmd: &str) -> bool {
        match r {
            Zval::Bool(false) => true,
            Zval::Arr(a) => a.is_empty(),
            Zval::Long(0) => cmd.eq_ignore_ascii_case("TYPE"),
            _ => false,
        }
    }

    /// ra_forward_call(): the method on the node of the first argument (or the node of multi()),
    /// in MULTI with the SADD to the index for a write when `index` is set; a failed read is tried on
    /// the previous ring, and with `autorehash` the key moves to its new node
    fn forward_call(&mut self, cmd: &str, args: Vec<Zval>, new_target: Option<*mut Redis>) -> Res<Zval> {
        if args.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let (i, key) = match self.multi {
            Some(i) => (i, vec![]),
            None => {
                let Zval::Str(key) = &args[0] else { return Err(fatal("Could not find key")) };
                (self.find_node(key), key.clone())
            }
        };
        if self.multi.is_some() {
            self.node_call(i, cmd, args)?;
            return Ok(Zval::Object("RedisArray".into()));
        }
        let is_write = !PURE_CMDS.iter().any(|c| c.eq_ignore_ascii_case(cmd));
        if self.index && is_write {
            self.node_call(i, "multi", vec![Zval::Long(MULTI)])?;
            self.node_call(i, cmd, args)?;
            self.node_call(i, "sadd", vec![Zval::str(INDEX_KEY), Zval::Str(key)])?;
            let r = self.node_call(i, "exec", vec![])?;
            return Ok(match r {
                Zval::Arr(a) => a.index(0).cloned().unwrap_or(Zval::Null),
                _ => Zval::Null,
            });
        }
        let mut r = self.node_call(i, cmd, args.clone())?;
        if !is_write {
            let target = new_target.unwrap_or(&mut self.nodes[i] as *mut Redis);
            if Self::call_failed(&r, cmd)
                && let Some(prev) = &mut self.prev
            {
                r = prev.forward_call(cmd, args, Some(target))?;
                self.warnings.append(&mut prev.warnings);
            }
            if self.auto_rehash
                && let Some(t) = new_target
                && !Self::call_failed(&r, cmd)
            {
                // SAFETY: the node of the newer ring that called this ring; it outlives the call
                let to = unsafe { &mut *t };
                move_key(&key, &mut self.nodes[i], to, &mut self.warnings)?;
            }
        }
        Ok(r)
    }

    fn mget_method(&mut self, v: &[Zval], argc: usize) -> Res<Zval> {
        if self.multi.is_some() {
            let args: Vec<Zval> = v[..argc].to_vec();
            return self.forward_call("MGET", args, None);
        }
        let Zval::Arr(keys) = &v[0] else { return Ok(Zval::Bool(false)) };
        if keys.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let mut pos = vec![];
        for k in keys.values() {
            let lookup = match k {
                Zval::Str(s) => s.clone(),
                Zval::Long(l) => l.to_string().into_bytes(),
                _ => return Err(fatal("MGET: all keys must be strings or longs")),
            };
            pos.push(self.find_node(&lookup));
        }
        let keys: Vec<Zval> = keys.values().cloned().collect();
        let mut tmp: Vec<Option<Zval>> = vec![None; keys.len()];
        for n in 0..self.nodes.len() {
            let idx: Vec<usize> = (0..keys.len()).filter(|&i| pos[i] == n).collect();
            if idx.is_empty() {
                continue;
            }
            let arg = Zval::Arr(PhpArray::list(idx.iter().map(|&i| keys[i].clone())));
            let Zval::Arr(r) = self.node_call(n, "MGET", vec![arg])? else { return Ok(Zval::Bool(false)) };
            for (j, &i) in idx.iter().enumerate() {
                if let Some(x) = r.index(j) {
                    tmp[i] = Some(x.clone());
                }
            }
        }
        Ok(Zval::Arr(PhpArray::list(tmp.into_iter().flatten())))
    }

    fn mset_method(&mut self, v: &[Zval], argc: usize) -> Res<Zval> {
        if self.multi.is_some() {
            let args: Vec<Zval> = v[..argc].to_vec();
            return self.forward_call("MSET", args, None);
        }
        let Zval::Arr(pairs) = &v[0] else { return Ok(Zval::Bool(false)) };
        if pairs.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let entries: Vec<(Vec<u8>, Zval, usize)> = pairs.iter().map(|(k, x)| (k.to_bytes(), x.clone(), self.find_node(&k.to_bytes()))).collect();
        for n in 0..self.nodes.len() {
            let mut arr = PhpArray::new();
            for (k, x, p) in &entries {
                if *p == n {
                    arr.set_str(k, x.clone());
                }
            }
            if arr.is_empty() {
                continue;
            }
            if self.index {
                self.node_call(n, "multi", vec![Zval::Long(MULTI)])?;
                self.node_call(n, "MSET", vec![Zval::Arr(arr.clone())])?;
                let members: Vec<Zval> = arr.iter().map(|(k, _)| Zval::Str(k.to_bytes())).collect();
                self.node_call(n, "SADD", [vec![Zval::str(INDEX_KEY)], members].concat())?;
                self.node_call(n, "exec", vec![])?;
            } else {
                self.node_call(n, "MSET", vec![Zval::Arr(arr)])?;
            }
        }
        Ok(Zval::Bool(true))
    }

    fn del_method(&mut self, kw: &str, v: &[Zval], argc: usize) -> Res<Zval> {
        let kw = kw.to_ascii_uppercase();
        if self.multi.is_some() {
            let args: Vec<Zval> = v[..argc].to_vec();
            return self.forward_call(&kw, args, None);
        }
        let keys: Vec<Zval> = match &v[0] {
            Zval::Arr(a) if argc == 1 => a.values().cloned().collect(),
            _ => v[..argc].to_vec(),
        };
        if keys.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let mut pos = vec![];
        for k in &keys {
            let Zval::Str(s) = k else { return Err(fatal("DEL: all keys must be string.")) };
            pos.push(self.find_node(s));
        }
        let mut total = 0;
        for n in 0..self.nodes.len() {
            let arr: Vec<Zval> = (0..keys.len()).filter(|&i| pos[i] == n).map(|i| keys[i].clone()).collect();
            if arr.is_empty() {
                continue;
            }
            let r = if self.index {
                self.node_call(n, "multi", vec![Zval::Long(MULTI)])?;
                self.node_call(n, &kw, vec![Zval::Arr(PhpArray::list(arr.clone()))])?;
                self.node_call(n, "SREM", [vec![Zval::str(INDEX_KEY)], arr].concat())?;
                // ra_index_exec(): the first result
                match self.node_call(n, "exec", vec![])? {
                    Zval::Arr(a) => a.index(0).cloned().unwrap_or(Zval::Null),
                    _ => Zval::Null,
                }
            } else {
                self.node_call(n, &kw, vec![Zval::Arr(PhpArray::list(arr))])?
            };
            if let Zval::Long(c) = r {
                total += c;
            }
        }
        Ok(Zval::Long(total))
    }

    /// _rehash($callback): every key of the previous ring that belongs to another node now is moved
    /// there; the callback gets the host and its number of keys
    pub fn rehash_with(&mut self, mut callback: impl FnMut(&str, i64)) -> Res<()> {
        let Some(mut prev) = self.prev.take() else { return Ok(()) };
        let mut out = Ok(());
        for i in 0..prev.nodes.len() {
            let host = prev.hosts[i].clone();
            let keys = if self.index { call(&mut prev.nodes[i], &mut self.warnings, "SMEMBERS", vec![Zval::str(INDEX_KEY)]) } else { call(&mut prev.nodes[i], &mut self.warnings, "KEYS", vec![Zval::str("*")]) };
            let keys = match keys {
                Ok(Zval::Arr(k)) if !k.is_empty() => k,
                Ok(_) => continue,
                Err(e) => {
                    out = Err(e);
                    break;
                }
            };
            callback(&host, keys.len() as i64);
            for k in keys.values() {
                let k = k.to_bytes();
                let pos = self.find_node(&k);
                if self.hosts[pos] != host
                    && let Err(e) = move_key(&k, &mut prev.nodes[i], &mut self.nodes[pos], &mut self.warnings)
                {
                    out = Err(e);
                    break;
                }
            }
        }
        self.prev = Some(prev);
        out
    }
}

/// the settings ra_make_array() gets
struct Settings {
    index: bool,
    pconnect: bool,
    retry_interval: i64,
    lazy: bool,
    connect_timeout: f64,
    read_timeout: f64,
    consistent: bool,
    algorithm: Option<String>,
    auth: Option<Zval>,
}

/// ra_move_key(): TYPE and TTL in a pipeline on the source, the value copied in a MULTI on the target
/// (SET / SETEX, HMSET, SADD, RPUSH, ZADD, then EXPIRE), the key deleted from the source (and its index)
fn move_key(key: &[u8], from: &mut Redis, to: &mut Redis, w: &mut Vec<String>) -> Res<()> {
    let k = || Zval::Str(key.to_vec());
    // ra_get_key_type()
    call(from, w, "multi", vec![Zval::Long(PIPELINE)])?;
    call(from, w, "TYPE", vec![k()])?;
    call(from, w, "TTL", vec![k()])?;
    let r = call(from, w, "exec", vec![])?;
    let mut res = [0i64; 2];
    let mut ok = true;
    if let Zval::Arr(a) = &r {
        for (i, v) in a.values().enumerate() {
            let Zval::Long(n) = v else {
                ok = false;
                break;
            };
            if i < 2 {
                res[i] = *n;
            }
        }
    }
    let mut success = false;
    if ok {
        let (typ, ttl) = (res[0], res[1]);
        call(to, w, "MULTI", vec![])?;
        let expire = |to: &mut Redis, w: &mut Vec<String>| -> Res<()> {
            if ttl > 0 {
                call(to, w, "EXPIRE", vec![k(), Zval::Long(ttl)])?;
            }
            Ok(())
        };
        success = match typ {
            // Redis::REDIS_STRING
            1 => match call(from, w, "GET", vec![k()])? {
                Zval::Str(v) => {
                    if ttl > 0 {
                        call(to, w, "SETEX", vec![k(), Zval::Long(ttl), Zval::Str(v)])?;
                    } else {
                        call(to, w, "SET", vec![k(), Zval::Str(v)])?;
                    }
                    true
                }
                _ => false,
            },
            // REDIS_SET, REDIS_LIST
            2 | 3 => {
                let items = if typ == 2 { call(from, w, "SMEMBERS", vec![k()])? } else { call(from, w, "LRANGE", vec![k(), Zval::Long(0), Zval::Long(-1)])? };
                match items {
                    Zval::Arr(items) => {
                        let mut args = vec![k()];
                        args.extend(items.values().cloned());
                        call(to, w, if typ == 2 { "SADD" } else { "RPUSH" }, args)?;
                        expire(to, w)?;
                        true
                    }
                    _ => false,
                }
            }
            // REDIS_ZSET
            4 => match call(from, w, "ZRANGE", vec![k(), Zval::Long(0), Zval::Long(-1), Zval::Bool(true)])? {
                Zval::Arr(pairs) => {
                    let mut args = vec![k()];
                    for (m, score) in pairs.iter() {
                        args.push(Zval::Double(score.to_double()));
                        args.push(match m {
                            Key::Int(i) => Zval::Long(*i),
                            Key::Str(s) => Zval::Str(s.clone()),
                        });
                    }
                    call(to, w, "ZADD", args)?;
                    expire(to, w)?;
                    true
                }
                _ => false,
            },
            // REDIS_HASH
            5 => match call(from, w, "HGETALL", vec![k()])? {
                Zval::Arr(fields) => {
                    call(to, w, "HMSET", vec![k(), Zval::Arr(fields)])?;
                    expire(to, w)?;
                    true
                }
                _ => false,
            },
            _ => false,
        };
    }
    if success {
        // ra_del_key(), ra_index_key()
        call(from, w, "MULTI", vec![])?;
        call(from, w, "DEL", vec![k()])?;
        call(from, w, "SREM", vec![Zval::str(INDEX_KEY), k()])?;
        call(from, w, "EXEC", vec![])?;
        call(to, w, "SADD", vec![Zval::str(INDEX_KEY), k()])?;
    }
    call(to, w, "EXEC", vec![])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution() {
        assert_eq!(extract_key(b"a{user1}b"), b"user1");
        assert_eq!(extract_key(b"a{}b"), b"");
        assert_eq!(extract_key(b"a{b"), b"a{b");
        assert_eq!(split_host("127.0.0.1:6380"), ("127.0.0.1".into(), 6380));
        assert_eq!(split_host("tls://h:6390"), ("tls://h".into(), 6390));
        assert_eq!(split_host("h"), ("h".into(), 6379));
        assert_eq!(split_host("/tmp/r.sock"), ("/tmp/r.sock".into(), 0));
        let ra = RedisArray::new(vec!["a:1".into(), "b:2".into(), "c:3".into()], RedisArrayOptions { lazy_connect: true, ..Default::default() }).unwrap();
        // crc32("") = 0 → the first node; crc32("foo") = 0x8c736521 → 3 * 0.549 = node 1
        assert_eq!(ra.target_index("{}x"), 0);
        assert_eq!(ra.target("foo"), "b:2");
        assert_eq!(ra.target("x{foo}y"), "b:2");
    }
}
