//! The methods of `\RedisCluster` (phpredis 6.1.0: redis_cluster.c and cluster_library.c) over PHP
//! values: [`RedisCluster::call_method`]. The commands are built as `\Redis` builds them (a template
//! \Redis in pipeline mode holds the options and returns the bytes and the reply callback), sent to
//! the master of the slot of their key (cluster_send_command(): MOVED updates the slot map, ASK sends
//! ASKING first) and the reply is read by cluster_check_response() (the first line, an error reply is
//! the last error) and the callback. Multi-key commands (MGET, MSET, MSETNX, DEL, UNLINK) go out in
//! batches of adjacent keys of one slot; commands for a node take a key or `[host, port]`; MULTI is
//! sent to a node with its first command and EXEC to every node of the transaction.
//!
//! Not ported: the slot cache (redis.clusters.cache_slots), clusters named in the ini settings
//! (redis.clusters.seeds …), replicas (OPT_SLAVE_FAILOVER is kept but every command goes to a
//! master, as the fake cluster has no replicas) and READONLY.

use std::collections::HashMap;
use std::time::Instant;

use crate::methods::{check_args, write_back, Args};
use crate::redis::*;
use crate::redis_cluster::{key_slot, Node, RedisCluster, FAILOVER_DISTRIBUTE_SLAVES, FAILOVER_NONE, OPT_SLAVE_FAILOVER, SLOTS};
use crate::zval::{atol, PhpArray, Zval};

/// redir_type
#[derive(Clone, Copy, Default, PartialEq)]
enum Redir {
    #[default]
    None,
    Moved,
    Ask,
}

/// a reply callback of cluster_library.c
#[derive(Clone)]
enum Cb {
    /// the \Redis reply callback of the command
    H(H),
    /// cluster_bool_resp: "+OK" is true
    Ok,
    /// cluster_ping_resp: "+PONG" is true
    Pong,
    /// cluster_mbulk_mget_resp for a batch of `n` keys (the last batch gives the value)
    Mget(i64, bool),
    /// cluster_del_resp
    Del(bool),
    /// cluster_mset_resp
    Mset(bool),
    /// cluster_msetnx_resp for a batch of `n` keys
    Msetnx(i64, bool),
}

/// a callback queued in MULTI mode (clusterFoldItem): the slot and the callback
struct Queued {
    slot: usize,
    cb: Cb,
}

/// the state of a \RedisCluster of the PHP-value API (redisCluster)
#[derive(Default)]
pub(crate) struct State {
    /// the options (c->flags) and the command builder
    tpl: Redis,
    timeout: f64,
    read_timeout: f64,
    persistent: bool,
    auth: Option<Zval>,
    /// c->err and c->clusterdown
    err: Option<Vec<u8>>,
    clusterdown: bool,
    /// the last redirection (redir_type, redir_host, redir_port, redir_slot)
    redir: Redir,
    redir_host: String,
    redir_port: u16,
    redir_slot: usize,
    /// c->flags->mode and the callbacks queued in MULTI mode
    mode: i64,
    queue: Vec<Queued>,
    multi_len: HashMap<usize, i64>,
    failover: i64,
    /// 1000 * (timeout + read_timeout) (0: no timeout)
    waitms: u64,
    /// c->cmd_sock (a node index) and the first line of the last reply (c->reply_type, c->line_reply)
    cmd_node: usize,
    reply: Vec<u8>,
    /// the warnings (E_WARNING) of the last call
    pub(crate) warnings: Vec<String>,
}

fn cluster_exc(m: impl Into<String>) -> Exception {
    Exception { class: "RedisClusterException", message: m.into() }
}

fn this() -> Zval {
    Zval::Object("RedisCluster".into())
}

/// the arguments of a RESP command as built by \Redis
fn parse_command(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    let mut i = bytes.iter().position(|&c| c == b'\n').map_or(bytes.len(), |p| p + 1);
    while i < bytes.len() {
        let Some(nl) = bytes[i..].iter().position(|&c| c == b'\n') else { break };
        let n = atol(&bytes[i + 1..i + nl]).max(0) as usize;
        let start = i + nl + 1;
        let end = (start + n).min(bytes.len());
        out.push(bytes[start..end].to_vec());
        i = end + 2;
    }
    out
}

/// the keys of a command that must hash to one slot (the slot checks of the command builders of
/// redis_commands.c) and the warning when they don't; the first key gives the command's slot
fn command_keys(args: &[Vec<u8>]) -> (Vec<Vec<u8>>, Option<&'static str>) {
    let name = args.first().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
    let at = |i: usize| args.get(i).cloned().into_iter().collect::<Vec<_>>();
    let range = |from: usize, to: usize| args.get(from..to.min(args.len()).max(from.min(args.len()))).map(|s| s.to_vec()).unwrap_or_default();
    let counted = |n_at: usize, extra: Vec<Vec<u8>>| {
        let n = args.get(n_at).map(|n| atol(n).max(0) as usize).unwrap_or(0);
        let mut k = extra;
        k.extend(range(n_at + 1, n_at + 1 + n));
        k
    };
    let n = args.len();
    match name.as_slice() {
        b"SINTER" | b"SUNION" | b"SDIFF" | b"SINTERSTORE" | b"SUNIONSTORE" | b"SDIFFSTORE" | b"EXISTS" | b"TOUCH" | b"PFCOUNT" => (range(1, n), Some("Not all keys hash to the same slot!")),
        b"BLPOP" | b"BRPOP" | b"BZPOPMIN" | b"BZPOPMAX" => (range(1, n.saturating_sub(1)), Some("Not all keys hash to the same slot!")),
        b"RENAME" | b"RENAMENX" | b"RPOPLPUSH" => (range(1, 3), Some("Keys don't hash to the same slot")),
        b"BRPOPLPUSH" => (range(1, 3), Some("Keys must hash to the same slot")),
        b"BITOP" => (range(2, n), Some("Warning, not all keys hash to the same slot!")),
        b"LCS" => (range(1, 3), Some("Warning, not all keys hash to the same slot!")),
        b"ZINTERSTORE" | b"ZUNIONSTORE" => (counted(2, at(1)), Some("All keys don't hash to the same slot!")),
        b"ZUNION" | b"ZINTER" => (counted(1, vec![]), Some("Not all keys hash to the same slot")),
        b"ZDIFF" => (counted(1, vec![]), Some("Not all keys map to the same slot!")),
        b"ZDIFFSTORE" => (counted(2, at(1)), Some("All keys must hash to the same slot")),
        b"ZRANGESTORE" => (range(1, 3), Some("destination and source keys must map to the same slot")),
        b"SINTERCARD" | b"ZINTERCARD" | b"LMPOP" | b"ZMPOP" => (counted(1, vec![]), Some("All keys don't hash to the same slot")),
        b"BLMPOP" | b"BZMPOP" => (counted(2, vec![]), Some("All keys don't hash to the same slot")),
        b"EVAL" | b"EVALSHA" | b"EVAL_RO" | b"EVALSHA_RO" => (counted(2, vec![]), Some("All keys do not map to the same slot")),
        b"SMOVE" => (range(1, 3), Some("Source and destination keys don't hash to the same slot!")),
        b"LMOVE" | b"BLMOVE" => (range(1, 3), Some("Both keys must hash to the same slot!")),
        b"PFMERGE" => (range(1, n), Some("All keys must hash to the same slot!")),
        b"COPY" => (range(1, 3), Some("Keys must hash to the same slot!")),
        b"XREAD" | b"XREADGROUP" => {
            let s = args.iter().position(|a| a.eq_ignore_ascii_case(b"STREAMS")).map_or(n, |i| i + 1);
            (range(s, s + (n - s) / 2), Some("Warning, not all keys hash to the same slot!"))
        }
        b"OBJECT" => (at(2), None),
        _ => (at(1), None),
    }
}

/// the options of the template \Redis that the reply callbacks use
fn sync(tpl: &Redis, r: &mut Redis) {
    r.serializer = tpl.serializer;
    r.prefix = tpl.prefix.clone();
    r.scan = tpl.scan;
    r.reply_literal = tpl.reply_literal;
    r.null_mbulk_as_null = tpl.null_mbulk_as_null;
    r.compression_level = tpl.compression_level;
}

/// a warning or exception text of \Redis' builders, as RedisCluster's
fn as_cluster(m: String) -> String {
    m.replace("Redis::", "RedisCluster::")
}

impl RedisCluster {
    /// `new RedisCluster($name, $seeds, $timeout, $read_timeout, $persistent, $auth, $context)`
    /// (redis_cluster_init(): cluster_validate_args(), cluster_init_seeds() and
    /// cluster_map_keyspace()): the object, or the RedisClusterException; the warnings either way
    pub fn construct(args: &[Zval]) -> (Res<RedisCluster>, Vec<String>) {
        let mut warnings = vec![];
        let r = Self::construct_with(args, &mut warnings);
        (r, warnings)
    }

    fn construct_with(args: &[Zval], warnings: &mut Vec<String>) -> Res<RedisCluster> {
        let (_, a) = check_args("RedisCluster", "__construct", args)?;
        if a.argc < 2 {
            // redis_cluster_load(): a cluster named in the redis.clusters.* ini settings (none here)
            return Err(cluster_exc("Couldn't find seeds for cluster"));
        }
        let timeout = a.v[2].to_double();
        let read_timeout = a.v[3].to_double();
        if timeout > i32::MAX as f64 {
            return Err(cluster_exc("Invalid timeout"));
        }
        if read_timeout > i32::MAX as f64 {
            return Err(cluster_exc("Invalid read timeout"));
        }
        // get_valid_seeds(): strings with a ':', without duplicates
        let mut seeds: Vec<Vec<u8>> = vec![];
        if let Zval::Arr(s) = &a.v[1] {
            for v in s.values() {
                let Zval::Str(seed) = v else {
                    warnings.push("RedisCluster::__construct(): Skipping non-string entry in seeds array".into());
                    continue;
                };
                if !seed.contains(&b':') {
                    warnings.push(format!("RedisCluster::__construct(): Seed '{}' not in host:port format, ignoring", String::from_utf8_lossy(seed)));
                    continue;
                }
                if !seeds.contains(seed) {
                    seeds.push(seed.clone());
                }
            }
        }
        if seeds.is_empty() {
            return Err(cluster_exc("No valid seeds detected"));
        }
        let mut c = RedisCluster {
            options: Default::default(),
            tls: false,
            nodes: vec![],
            masters: vec![],
            slots: vec![None; SLOTS],
            prefix: String::new(),
            options_set: vec![],
            php: State::default(),
        };
        c.php.timeout = timeout;
        c.php.read_timeout = read_timeout;
        c.php.persistent = a.v[4].truthy();
        c.php.auth = match &a.v[5] {
            Zval::Null => None,
            v => Some(v.clone()),
        };
        c.php.waitms = (1000.0 * (timeout + read_timeout)) as u64;
        // cluster_init_seeds(): the seeds in a random order
        let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        for i in (1..seeds.len()).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            seeds.swap(i, (x % (i as u64 + 1)) as usize);
        }
        // cluster_map_keyspace(): CLUSTER SLOTS on the first seed that answers
        let mut mapped = false;
        for seed in &seeds {
            let seed = String::from_utf8_lossy(seed).into_owned();
            let (host, port) = seed.rsplit_once(':').map(|(h, p)| (h.to_string(), atol(p.as_bytes()) as u16)).unwrap_or_default();
            let mut sock = c.new_redis(&host, port);
            if sock.server_open().is_err() {
                continue;
            }
            if let Ok(Reply::Array(Some(ranges))) = sock.call(vec![b"CLUSTER".to_vec(), b"SLOTS".to_vec()]) {
                if !ranges.is_empty() {
                    mapped = c.map_slots_php(&ranges);
                    if !mapped {
                        c.slots = vec![None; SLOTS];
                    }
                }
            }
            sock.disconnect(false, true);
            if mapped {
                break;
            }
        }
        if !mapped {
            return Err(cluster_exc("Couldn't map cluster keyspace using any provided seed"));
        }
        Ok(c)
    }

    /// redis_sock_create() for a node: not connected (cluster_sock_open() connects it)
    fn new_redis(&self, host: &str, port: u16) -> Redis {
        let mut r = Redis::new();
        r.host = host.to_string();
        r.port = port;
        r.has_sock = true;
        r.timeout = self.php.timeout;
        r.read_timeout = self.php.read_timeout;
        r.persistent = self.php.persistent;
        r.auth = self.php.auth.clone();
        r
    }

    fn new_node(&mut self, host: &str, port: u16, slot: usize) -> usize {
        let redis = self.new_redis(host, port);
        self.nodes.push(Node { host: host.to_string(), port, redis, slot });
        self.nodes.len() - 1
    }

    fn find_node(&self, host: &str, port: u16) -> Option<usize> {
        self.nodes.iter().position(|n| n.host == host && n.port == port)
    }

    /// cluster_map_slots(): a node for every master of CLUSTER SLOTS (its first slot kept), the
    /// replicas checked but not used
    fn map_slots_php(&mut self, ranges: &[Reply]) -> bool {
        self.nodes.clear();
        self.masters.clear();
        let int = |r: Option<&Reply>| match r {
            Some(Reply::Int(i)) => Some(*i),
            _ => None,
        };
        let host_port = |r: Option<&Reply>| match r {
            Some(Reply::Array(Some(m))) if m.len() >= 2 => match (&m[0], &m[1]) {
                (Reply::Bulk(Some(h)), Reply::Int(p)) => Some((String::from_utf8_lossy(h).into_owned(), *p as u16)),
                _ => None,
            },
            _ => None,
        };
        for r in ranges {
            let Reply::Array(Some(parts)) = r else { return false };
            if parts.len() < 3 {
                return false;
            }
            let (Some(low), Some(high), Some((host, port))) = (int(parts.first()), int(parts.get(1)), host_port(parts.get(2))) else {
                return false;
            };
            let low = low.max(0) as usize;
            let i = match self.find_node(&host, port) {
                Some(i) => i,
                None => {
                    for replica in &parts[3..] {
                        if host_port(Some(replica)).is_none() {
                            return false;
                        }
                    }
                    let i = self.new_node(&host, port, low);
                    self.masters.push(i);
                    i
                }
            };
            for s in low..=(high.max(0) as usize).min(SLOTS - 1) {
                self.slots[s] = Some(i);
            }
        }
        true
    }

    /// the warnings (E_WARNING) of the last call
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.php.warnings)
    }

    fn warn(&mut self, name: &str, m: &str) {
        self.php.warnings.push(format!("RedisCluster::{name}(): {m}"));
    }

    // ---- cluster_library.c: sending and reading ----

    /// CLUSTER_SEND_PAYLOAD: the node connected (cluster_sock_open()), then the bytes
    fn payload(&mut self, i: usize, bytes: &[u8]) -> bool {
        let r = &mut self.nodes[i].redis;
        if (r.conn.is_none() || r.status != Status::Ready) && r.server_open().is_err() {
            return false;
        }
        r.send(bytes).is_ok()
    }

    /// cluster_send_direct(): a command and its status reply ("+…")
    fn send_direct(&mut self, i: usize, cmd: &str) -> bool {
        if !self.payload(i, &command(&[cmd.as_bytes().to_vec()])) {
            return false;
        }
        let r = &mut self.nodes[i].redis;
        let mut line = vec![];
        match r.conn.as_mut() {
            Some(c) => matches!(std::io::BufRead::read_until(c, b'\n', &mut line), Ok(n) if n > 0) && line.first() == Some(&b'+'),
            None => false,
        }
    }

    /// cluster_sock_write(): ASKING first after an ASK; when the node fails and the command is not
    /// directed, any other node takes it
    fn sock_write(&mut self, bytes: &[u8], direct: bool) -> bool {
        let node = self.php.cmd_node;
        if self.php.redir == Redir::Ask && !self.send_direct(node, "ASKING") {
            return false;
        }
        if self.payload(node, bytes) {
            return true;
        }
        if direct {
            return false;
        }
        for i in 0..self.nodes.len() {
            if i != node && self.payload(i, bytes) {
                self.php.cmd_node = i;
                return true;
            }
        }
        false
    }

    /// cluster_check_response(): the first line of the reply; -1 on a read error, 1 for MOVED / ASK
    /// (the redirection kept), 0 otherwise (an error reply is the last error)
    fn check_response(&mut self) -> i32 {
        self.php.err = None;
        self.php.clusterdown = false;
        self.php.reply.clear();
        let r = &mut self.nodes[self.php.cmd_node].redis;
        if r.conn.is_none() || !matches!(r.check_eof(true, true), Ok(true)) {
            return -1;
        }
        let mut line = vec![];
        let ok = match r.conn.as_mut() {
            Some(c) => matches!(std::io::BufRead::read_until(c, b'\n', &mut line), Ok(n) if n > 0),
            None => false,
        };
        if !ok || !line.ends_with(b"\n") {
            return -1;
        }
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.first() == Some(&b'-') {
            let msg = &line[1..];
            for (kw, moved) in [(&b"MOVED "[..], true), (b"ASK ", false)] {
                if let Some(rest) = msg.strip_prefix(kw) {
                    return if self.set_redirection(rest, moved) { 1 } else { -1 };
                }
            }
            self.php.clusterdown = msg.starts_with(b"CLUSTERDOWN");
            self.php.err = Some(msg.to_vec());
        }
        self.php.reply = line;
        0
    }

    /// cluster_set_redirection(): "<slot> <host>:<port>"
    fn set_redirection(&mut self, msg: &[u8], moved: bool) -> bool {
        let msg = String::from_utf8_lossy(msg);
        let Some((slot, addr)) = msg.split_once(' ') else { return false };
        let Some((host, port)) = addr.rsplit_once(':') else { return false };
        self.php.redir = if moved { Redir::Moved } else { Redir::Ask };
        self.php.redir_host = host.to_string();
        self.php.redir_port = atol(port.as_bytes()) as u16;
        self.php.redir_slot = (atol(slot.as_bytes()).max(0) as usize).min(SLOTS - 1);
        true
    }

    /// cluster_update_slot(): the slot of a MOVED goes to its node (a new one when unknown)
    fn update_slot(&mut self) {
        let (slot, host, port) = (self.php.redir_slot, self.php.redir_host.clone(), self.php.redir_port);
        let node = match self.slots[slot] {
            Some(cur) if self.nodes[cur].host == host && self.nodes[cur].port == port => return,
            _ => match self.find_node(&host, port) {
                Some(n) => n,
                None => self.new_node(&host, port, slot),
            },
        };
        self.slots[slot] = Some(node);
        self.nodes[node].slot = slot;
    }

    /// cluster_send_command(): the command to the master of its slot, following MOVED and ASK until
    /// a reply that is neither (or the timeout); the node that answered
    fn send_command(&mut self, slot: usize, bytes: &[u8]) -> Res<usize> {
        let Some(node) = self.slots[slot] else {
            return Err(cluster_exc(format!("The slot {slot} is not covered by any node in this cluster")));
        };
        self.php.cmd_node = node;
        let start = Instant::now();
        let mut timedout = false;
        let mut resp;
        loop {
            let node = self.php.cmd_node;
            if self.php.mode == MULTI && self.nodes[node].redis.mode != MULTI {
                if !self.send_direct(node, "MULTI") {
                    return Err(cluster_exc("Unable to enter MULTI mode on requested slot"));
                }
                self.nodes[node].redis.mode = MULTI;
            }
            if !self.sock_write(bytes, false) {
                return Err(cluster_exc("Can't communicate with any node in the cluster"));
            }
            resp = self.check_response();
            if resp <= 0 {
                break;
            }
            if self.php.mode == MULTI {
                return Err(cluster_exc("Can't process MULTI sequence when cluster is resharding"));
            }
            match self.php.redir {
                Redir::Moved => {
                    self.update_slot();
                    self.php.cmd_node = self.slots[slot].unwrap_or(self.php.cmd_node);
                }
                Redir::Ask => {
                    let (host, port) = (self.php.redir_host.clone(), self.php.redir_port);
                    self.php.cmd_node = match self.find_node(&host, port) {
                        Some(n) => n,
                        None => self.new_node(&host, port, self.php.redir_slot),
                    };
                }
                Redir::None => {}
            }
            timedout = self.php.waitms > 0 && start.elapsed().as_millis() as u64 >= self.php.waitms;
            if self.php.clusterdown || timedout {
                break;
            }
        }
        if self.php.clusterdown {
            return Err(cluster_exc("The Redis Cluster is down (CLUSTERDOWN)"));
        }
        if timedout || resp == -1 {
            self.nodes[self.php.cmd_node].redis.disconnect(true, true);
            return Err(cluster_exc(if timedout { "Timed out attempting to find data in the correct node!" } else { "Error processing response from Redis node!" }));
        }
        self.php.redir = Redir::None;
        Ok(self.php.cmd_node)
    }

    /// cluster_send_slot(): a command to the master of a slot without redirections; the reply's type
    /// must be `expect` (None: any)
    fn send_slot(&mut self, slot: usize, bytes: &[u8], expect: Option<u8>) -> Option<usize> {
        let node = self.slots[slot]?;
        self.php.cmd_node = node;
        if self.php.mode == MULTI && self.nodes[node].redis.mode != MULTI {
            if !self.send_direct(node, "MULTI") {
                return None;
            }
            self.nodes[node].redis.mode = MULTI;
        }
        if !self.sock_write(bytes, true) || self.check_response() != 0 {
            return None;
        }
        if let Some(t) = expect {
            if self.php.reply.first() != Some(&t) {
                return None;
            }
        }
        Some(self.php.cmd_node)
    }

    /// the reply callback on the reply whose first line check_response() read; Some(value) unless an
    /// intermediate batch of a multi-key command (its value is in `acc`)
    fn apply_cb(&mut self, node: usize, cb: &Cb, acc: &mut Option<Zval>) -> Res<Option<Zval>> {
        let line = std::mem::take(&mut self.php.reply);
        let err = line.first() == Some(&b'-');
        let r = &mut self.nodes[node].redis;
        sync(&self.php.tpl, r);
        Ok(match cb {
            _ if err && matches!(cb, Cb::H(_) | Cb::Ok | Cb::Pong) => Some(Zval::Bool(false)),
            Cb::Ok => Some(Zval::Bool(line == b"+OK")),
            Cb::Pong => Some(Zval::Bool(line == b"+PONG")),
            Cb::H(h) => {
                r.pushback = Some(line);
                let v = r.apply(h);
                r.pushback = None;
                Some(v?)
            }
            Cb::Mget(n, last) => {
                let mut a = match acc.take() {
                    Some(Zval::Arr(a)) => a,
                    _ => PhpArray::new(),
                };
                if line.first() == Some(&b'*') && atol(&line[1..]) != -1 {
                    let items = r.mbulk_items(atol(&line[1..]), true)?;
                    for v in items {
                        a.push(v);
                    }
                } else {
                    for _ in 0..*n {
                        a.push(Zval::Bool(false));
                    }
                }
                if *last {
                    Some(Zval::Arr(a))
                } else {
                    *acc = Some(Zval::Arr(a));
                    None
                }
            }
            Cb::Del(last) => {
                let mut total = acc.take().map(|v| v.to_long()).unwrap_or(0);
                if line.first() == Some(&b':') {
                    total += atol(&line[1..]);
                }
                if *last {
                    Some(Zval::Long(total))
                } else {
                    *acc = Some(Zval::Long(total));
                    None
                }
            }
            Cb::Mset(last) => {
                if *last {
                    Some(Zval::Bool(true))
                } else {
                    None
                }
            }
            Cb::Msetnx(n, last) => {
                let mut a = match acc.take() {
                    Some(Zval::Arr(a)) => a,
                    _ => PhpArray::new(),
                };
                for _ in 0..*n {
                    a.push(if line.first() == Some(&b':') { Zval::Long(atol(&line[1..])) } else { Zval::Bool(false) });
                }
                if *last {
                    Some(Zval::Arr(a))
                } else {
                    *acc = Some(Zval::Arr(a));
                    None
                }
            }
        })
    }

    /// a command for a slot: its reply through the callback, or queued in MULTI mode ($this)
    fn process(&mut self, slot: usize, bytes: &[u8], cb: Cb) -> Res<Zval> {
        let node = self.send_command(slot, bytes)?;
        if self.php.mode == MULTI {
            self.php.queue.push(Queued { slot, cb });
            return Ok(this());
        }
        Ok(self.apply_cb(node, &cb, &mut None)?.unwrap_or(Zval::Bool(false)))
    }

    // ---- the methods ----

    /// $cluster->$name(...$args): the PHP return value or the exception it throws; the SCAN
    /// iterators are updated in `args`; warnings are in [`RedisCluster::take_warnings`]
    pub fn call_method(&mut self, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        self.php.warnings.clear();
        // zpp is looser than the signatures here
        if name.eq_ignore_ascii_case("watch") && args.is_empty() {
            return Ok(Zval::Bool(false));
        }
        if name.eq_ignore_ascii_case("script") && args.len() < 2 {
            self.warn("script", "Command requires at least an argument to direct to a node");
            return Ok(Zval::Bool(false));
        }
        // pfcount() takes an array of keys too (redis_pfcount_cmd), as \Redis' does
        let class = if name.eq_ignore_ascii_case("pfcount") { "Redis" } else { "RedisCluster" };
        let (sig, mut a) = check_args(class, name, args).map_err(|e| Exception { class: e.class, message: as_cluster(e.message) })?;
        let out = self.dispatch(&sig.name, &mut a);
        write_back(&sig, &a, args);
        out
    }

    /// a method of the template \Redis that sends nothing (options, _prefix, _serialize …)
    fn tpl_call(&mut self, name: &str, a: &mut Args) -> Res<Zval> {
        let tpl = &mut self.php.tpl;
        tpl.warnings.clear();
        let r = tpl.dispatch(name, a);
        let w: Vec<String> = tpl.warnings.drain(..).map(as_cluster).collect();
        self.php.warnings.extend(w);
        r.map_err(|e| Exception { class: e.class, message: as_cluster(e.message) })
    }

    /// the bytes and the reply callback that \Redis builds for a method (None when it builds no
    /// command: its value is the result)
    fn build(&mut self, name: &str, a: &mut Args) -> Res<Result<(Vec<u8>, H), Zval>> {
        let tpl = &mut self.php.tpl;
        tpl.mode = PIPELINE;
        tpl.pipeline_buf.clear();
        tpl.callbacks.clear();
        tpl.pipeline_multi = None;
        tpl.warnings.clear();
        let r = tpl.dispatch(name, a);
        tpl.mode = ATOMIC;
        let bytes = std::mem::take(&mut tpl.pipeline_buf);
        let h = tpl.callbacks.pop();
        tpl.callbacks.clear();
        let w: Vec<String> = tpl.warnings.drain(..).map(as_cluster).collect();
        self.php.warnings.extend(w);
        let r = r.map_err(|e| Exception { class: e.class, message: as_cluster(e.message) })?;
        Ok(match h {
            Some(h) if !bytes.is_empty() => Ok((bytes, h)),
            _ => Err(r),
        })
    }

    /// CLUSTER_PROCESS_CMD: a command for the slot of its key
    fn key_command(&mut self, name: &str, a: &mut Args) -> Res<Zval> {
        let (bytes, h) = match self.build(name, a)? {
            Ok(b) => b,
            Err(v) => return Ok(v),
        };
        let args = parse_command(&bytes);
        let (keys, msg) = command_keys(&args);
        let slot = keys.first().map(|k| key_slot(k)).unwrap_or(0);
        if let Some(msg) = msg {
            if keys.iter().any(|k| key_slot(k) != slot) {
                self.warn(name, msg);
                return Ok(Zval::Bool(false));
            }
        }
        self.process(slot, &bytes, Cb::H(h))
    }

    fn dispatch(&mut self, name: &str, a: &mut Args) -> Res<Zval> {
        let m = name.to_ascii_lowercase();
        match m.as_str() {
            "__construct" => {
                let (r, w) = RedisCluster::construct(&a.v[..a.argc]);
                *self = r?;
                self.php.warnings = w;
                Ok(Zval::Null)
            }
            "_masters" => Ok(Zval::Arr(PhpArray::list(self.nodes.iter().map(|n| Zval::Arr(PhpArray::list([Zval::str(&n.host), Zval::Long(n.port as i64)])))))),
            "_redir" => Ok(if self.php.redir_host.is_empty() { Zval::Null } else { Zval::str(format!("{}:{}", self.php.redir_host, self.php.redir_port)) }),
            "getlasterror" => Ok(self.php.err.as_ref().map(|e| Zval::Str(e.clone())).unwrap_or(Zval::Null)),
            "clearlasterror" => {
                self.php.err = None;
                Ok(Zval::Bool(true))
            }
            "getmode" => Ok(Zval::Long(self.php.mode)),
            "close" => {
                for n in self.nodes.iter_mut() {
                    n.redis.disconnect(true, true);
                }
                Ok(Zval::Bool(true))
            }
            "getoption" if a.v[0].to_long() == OPT_SLAVE_FAILOVER => Ok(Zval::Long(self.php.failover)),
            "setoption" if a.v[0].to_long() == OPT_SLAVE_FAILOVER => {
                let v = a.v[1].to_long();
                let ok = (FAILOVER_NONE..=FAILOVER_DISTRIBUTE_SLAVES).contains(&v);
                if ok {
                    self.php.failover = v;
                }
                Ok(Zval::Bool(ok))
            }
            "getoption" | "setoption" | "_prefix" | "_serialize" | "_unserialize" | "_compress" | "_uncompress" | "_pack" | "_unpack" => self.tpl_call(name, a),
            "multi" => {
                if a.v[0].to_long() != MULTI {
                    self.warn(name, "RedisCluster does not support PIPELINING");
                }
                if self.php.mode == MULTI {
                    self.warn(name, "RedisCluster is already in MULTI mode, ignoring");
                    return Ok(Zval::Bool(false));
                }
                self.php.mode = MULTI;
                Ok(this())
            }
            "exec" => self.exec_method(name),
            "discard" => {
                if self.php.mode == ATOMIC {
                    self.warn(name, "Cluster is not in MULTI mode");
                    return Ok(Zval::Bool(false));
                }
                let queue = std::mem::take(&mut self.php.queue);
                if self.abort_exec(&queue) < 0 {
                    self.php.mode = ATOMIC;
                    self.php.multi_len.clear();
                }
                Ok(Zval::Bool(true))
            }
            "watch" => self.watch_method(name, a),
            "unwatch" => {
                for slot in 0..SLOTS {
                    let Some(n) = self.slots[slot] else { continue };
                    if !self.nodes[n].redis.watching {
                        continue;
                    }
                    if self.send_slot(slot, &command(&[b"UNWATCH".to_vec()]), Some(b'+')).is_none() {
                        return Ok(Zval::Bool(false));
                    }
                    self.nodes[n].redis.watching = false;
                }
                Ok(Zval::Bool(true))
            }
            "mget" | "del" | "unlink" => self.mkey_method(&m, a),
            "mset" | "msetnx" => self.mset_method(&m, a),
            "keys" => {
                let p = a.v[0].to_bytes();
                let bytes = command(&[b"KEYS".to_vec(), self.php.tpl.key(&p)]);
                let mut out = PhpArray::new();
                for i in 0..self.nodes.len() {
                    let slot = self.nodes[i].slot;
                    // a failed send is an E_ERROR in phpredis
                    let Some(node) = self.send_slot(slot, &bytes, Some(b'*')) else { return Ok(Zval::Bool(false)) };
                    let n = atol(&self.php.reply[1..]);
                    let items = self.nodes[node].redis.mbulk_items(n, false)?;
                    for v in items {
                        if let Zval::Str(_) = v {
                            out.push(v);
                        }
                    }
                }
                Ok(Zval::Arr(out))
            }
            "scan" | "hscan" | "sscan" | "zscan" => {
                if self.php.mode == MULTI {
                    return Err(cluster_exc("SCAN type commands can't be called in MULTI mode"));
                }
                let slot = if m == "scan" {
                    let start = a.v[0].is_null();
                    let done = !start && match &a.v[0] {
                        Zval::Str(s) => atol(s) == 0,
                        v => v.to_long() == 0,
                    };
                    if done {
                        return Ok(Zval::Bool(false));
                    }
                    let node = a.v[1].clone();
                    let Some(slot) = self.directed_slot(name, &node) else { return Ok(Zval::Bool(false)) };
                    slot
                } else {
                    let k = self.php.tpl.key(&a.v[0].to_bytes());
                    key_slot(&k)
                };
                let Some(node) = self.slots[slot] else {
                    return Err(cluster_exc(format!("The slot {slot} is not covered by any node in this cluster")));
                };
                let tpl = &self.php.tpl;
                let r = &mut self.nodes[node].redis;
                sync(tpl, r);
                if m == "scan" {
                    let mut sa = Args { v: vec![a.v[0].clone(), a.v[2].clone(), a.v[3].clone(), Zval::Null], argc: 4 };
                    let out = r.dispatch("scan", &mut sa);
                    a.v[0] = sa.v[0].clone();
                    out
                } else {
                    r.dispatch(&m, a)
                }
            }
            "ping" | "echo" | "dbsize" | "lastsave" | "save" | "bgsave" | "bgrewriteaof" | "role" | "time" | "randomkey" | "flushdb" | "flushall" | "info" | "rawcommand" | "client" | "cluster" | "config" | "pubsub" | "slowlog" | "script" | "acl" => self.node_method(name, &m, a),
            _ => self.key_command(name, a),
        }
    }

    /// cluster_cmd_get_slot(): the slot of a key, or the first slot of the node [host, port]
    fn directed_slot(&mut self, name: &str, v: &Zval) -> Option<usize> {
        match v {
            Zval::Str(_) | Zval::Long(_) | Zval::Double(_) => {
                let k = self.php.tpl.key(&v.to_bytes());
                Some(key_slot(&k))
            }
            Zval::Arr(x) if x.len() == 2 => {
                let vals: Vec<&Zval> = x.values().collect();
                let (Zval::Str(h), Zval::Long(p)) = (vals[0], vals[1]) else {
                    self.warn(name, "Directed commands must be passed a key or [host,port] array");
                    return None;
                };
                let host = String::from_utf8_lossy(h).into_owned();
                let found = (0..SLOTS).find(|&s| self.slots[s].is_some_and(|n| self.nodes[n].host == host && self.nodes[n].port as i64 == *p));
                if found.is_none() {
                    self.warn(name, &format!("Unknown node {host}:{p}"));
                }
                found
            }
            _ => {
                self.warn(name, "Directed commands must be passed a key or [host,port] array");
                None
            }
        }
    }

    /// the commands for a node (a key or [host, port] first)
    fn node_method(&mut self, name: &str, m: &str, a: &mut Args) -> Res<Zval> {
        let s = |x: &str| x.as_bytes().to_vec();
        let raw = matches!(m, "cluster" | "config" | "pubsub" | "slowlog");
        if raw && self.php.mode == MULTI {
            self.warn(name, "Command can't be issued in MULTI mode");
            return Ok(Zval::Bool(false));
        }
        if m == "client" {
            let sub = a.v[1].to_bytes().to_ascii_lowercase();
            if !matches!(sub.as_slice(), b"list" | b"kill" | b"getname" | b"setname") {
                self.warn(name, "Invalid CLIENT subcommand (LIST, KILL, GETNAME, and SETNAME are valid");
                return Ok(Zval::Bool(false));
            }
        }
        let target = a.v[0].clone();
        let Some(mut slot) = self.directed_slot(name, &target) else { return Ok(Zval::Bool(false)) };
        if m == "acl" {
            // "slot = cluster_cmd_get_slot(c, z_args) < 0": the comparison is the slot (0)
            slot = 0;
        }
        let rest = |a: &Args| Args { v: a.v[1..].to_vec(), argc: a.argc.saturating_sub(1) };
        let (bytes, cb, expect, exc) = match m {
            "ping" => {
                let mut c = vec![s("PING")];
                let msg = !a.v[1].is_null();
                if msg {
                    c.push(a.v[1].to_bytes());
                }
                (command(&c), if msg { Cb::H(H::Str(false)) } else { Cb::Pong }, Some(if msg { b'$' } else { b'+' }), "Unable to send command at a specific node")
            }
            "flushdb" | "flushall" => {
                let mut c = vec![m.to_ascii_uppercase().into_bytes()];
                if a.v[1].truthy() {
                    c.push(s("ASYNC"));
                }
                (command(&c), Cb::Ok, Some(b'+'), "Unable to send command at a specific node")
            }
            "client" => {
                let sub = a.v[1].to_bytes();
                let lower = sub.to_ascii_lowercase();
                let mut c = vec![s("CLIENT"), sub];
                if !a.v[2].is_null() {
                    c.push(a.v[2].to_bytes());
                }
                let cb = match lower.as_slice() {
                    b"list" => Cb::H(H::ClientList),
                    b"getname" => Cb::H(H::Str(false)),
                    _ => Cb::Ok,
                };
                (command(&c), cb, None, "Unable to send command at a specific node")
            }
            "save" | "bgsave" | "bgrewriteaof" => (command(&[m.to_ascii_uppercase().into_bytes()]), Cb::Ok, Some(b'+'), "Unable to send command at a specific node"),
            "cluster" | "config" | "pubsub" | "slowlog" | "acl" => {
                let mut c = vec![m.to_ascii_uppercase().into_bytes()];
                for v in &a.v[1..] {
                    c.push(v.to_bytes());
                }
                (command(&c), Cb::H(H::Variant), None, if m == "acl" { "Unabler to send ACL command" } else { "Couldn't send command to node" })
            }
            _ => {
                let mut ra = rest(a);
                let (bytes, h) = match self.build(name, &mut ra)? {
                    Ok(b) => b,
                    Err(v) => return Ok(v),
                };
                let (expect, exc) = match m {
                    "dbsize" | "lastsave" => (Some(b':'), "Unable to send command at a specific node"),
                    "role" | "time" => (Some(b'*'), "Unable to send command at a specific node"),
                    "randomkey" | "echo" => (Some(b'$'), "Unable to send command at a specific node"),
                    "info" => (Some(b'$'), "Unable to send INFO command to specific node"),
                    "rawcommand" => (None, "Unable to send command to the specified node"),
                    "script" => (None, "Couldn't send command to node"),
                    _ => (None, "Unable to send command at a specific node"),
                };
                (bytes, Cb::H(h), expect, exc)
            }
        };
        let Some(node) = self.send_slot(slot, &bytes, expect) else { return Err(cluster_exc(exc)) };
        if self.php.mode == MULTI {
            self.php.queue.push(Queued { slot, cb });
            return Ok(if m == "rawcommand" { Zval::Null } else { this() });
        }
        Ok(self.apply_cb(node, &cb, &mut None)?.unwrap_or(Zval::Bool(false)))
    }

    /// cluster_mkey_cmd(): MGET, DEL and UNLINK in batches of adjacent keys of one slot
    fn mkey_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let keys: Vec<Zval> = match (&a.v[0], a.argc) {
            (Zval::Arr(x), 1) => x.values().cloned().collect(),
            _ if m == "mget" => vec![],
            _ => a.v[..a.argc].to_vec(),
        };
        if keys.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let keys: Vec<Vec<u8>> = keys.iter().map(|k| self.php.tpl.key(&k.to_bytes())).collect();
        let mut batches: Vec<(usize, Vec<Vec<u8>>)> = vec![];
        for k in keys {
            let slot = key_slot(&k);
            match batches.last_mut() {
                Some((s, ks)) if *s == slot => ks.push(k),
                _ => batches.push((slot, vec![k])),
            }
        }
        let kw = m.to_ascii_uppercase().into_bytes();
        let mut acc = None;
        let mut out = None;
        let n = batches.len();
        for (i, (slot, ks)) in batches.into_iter().enumerate() {
            let last = i + 1 == n;
            let cb = if m == "mget" { Cb::Mget(ks.len() as i64, last) } else { Cb::Del(last) };
            let mut c = vec![kw.clone()];
            c.extend(ks);
            let node = self.send_command(slot, &command(&c))?;
            if self.php.err.is_some() {
                return Ok(Zval::Bool(false));
            }
            if self.php.mode == MULTI {
                self.php.queue.push(Queued { slot, cb });
                continue;
            }
            out = self.apply_cb(node, &cb, &mut acc)?;
        }
        Ok(if self.php.mode == MULTI { this() } else { out.unwrap_or(Zval::Bool(false)) })
    }

    /// cluster_mset_cmd(): MSET and MSETNX in batches of adjacent keys of one slot
    fn mset_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let Zval::Arr(pairs) = &a.v[0] else { return Ok(Zval::Bool(false)) };
        if pairs.is_empty() {
            return Ok(Zval::Bool(false));
        }
        let mut batches: Vec<(usize, Vec<Vec<u8>>)> = vec![];
        for (k, v) in pairs.iter() {
            let key = self.php.tpl.key(&k.to_bytes());
            let val = self.php.tpl.serialize(v);
            let slot = key_slot(&key);
            match batches.last_mut() {
                Some((s, kv)) if *s == slot => kv.extend([key, val]),
                _ => batches.push((slot, vec![key, val])),
            }
        }
        let kw = m.to_ascii_uppercase().into_bytes();
        let mut acc = None;
        let mut out = None;
        let n = batches.len();
        for (i, (slot, kv)) in batches.into_iter().enumerate() {
            let last = i + 1 == n;
            let cb = if m == "mset" { Cb::Mset(last) } else { Cb::Msetnx(kv.len() as i64 / 2, last) };
            let mut c = vec![kw.clone()];
            c.extend(kv);
            let node = self.send_command(slot, &command(&c))?;
            if self.php.err.is_some() {
                return Ok(Zval::Bool(false));
            }
            if self.php.mode == MULTI {
                self.php.queue.push(Queued { slot, cb });
                continue;
            }
            out = self.apply_cb(node, &cb, &mut acc)?;
        }
        Ok(if self.php.mode == MULTI { this() } else { out.unwrap_or(Zval::Bool(false)) })
    }

    /// WATCH: the keys grouped by slot, one WATCH per slot (all sent for the slot of the first key,
    /// as phpredis 6.1.0 does)
    fn watch_method(&mut self, name: &str, a: &Args) -> Res<Zval> {
        if self.php.mode == MULTI {
            self.warn(name, "WATCH command not allowed in MULTI mode");
            return Ok(Zval::Bool(false));
        }
        let mut groups: Vec<(usize, Vec<Vec<u8>>)> = vec![];
        for v in &a.v[..a.argc] {
            let k = self.php.tpl.key(&v.to_bytes());
            let slot = key_slot(&k);
            if self.slots[slot].is_none() {
                return Err(cluster_exc("Can't issue WATCH command as the keyspace isn't fully mapped"));
            }
            match groups.iter_mut().find(|(s, _)| *s == slot) {
                Some((_, ks)) => ks.push(k),
                None => groups.push((slot, vec![k])),
            }
        }
        let Some(&(first, _)) = groups.first() else { return Ok(Zval::Bool(false)) };
        for (slot, ks) in groups {
            let mut c = vec![b"WATCH".to_vec()];
            c.extend(ks);
            self.send_command(first, &command(&c))?;
            if let Some(n) = self.slots[slot] {
                self.nodes[n].redis.watching = true;
            }
        }
        Ok(Zval::Bool(true))
    }

    /// cluster_abort_exec(): DISCARD on the nodes in MULTI mode
    fn abort_exec(&mut self, queue: &[Queued]) -> i32 {
        for q in queue {
            let Some(n) = self.slots[q.slot] else { continue };
            if self.nodes[n].redis.mode != MULTI {
                continue;
            }
            // cluster_send_discard() returns -1 when cluster_send_direct() succeeds (0), so the
            // connections are always dropped after a DISCARD
            if self.send_direct(n, "DISCARD") {
                for node in self.nodes.iter_mut() {
                    node.redis.disconnect(false, true);
                }
                return -1;
            }
            self.nodes[n].redis.mode = ATOMIC;
            self.nodes[n].redis.watching = false;
        }
        self.php.mode = ATOMIC;
        0
    }

    /// exec(): EXEC on every node of the transaction, then the queued callbacks in order
    /// (cluster_multi_mbulk_resp())
    fn exec_method(&mut self, name: &str) -> Res<Zval> {
        if self.php.mode == ATOMIC {
            self.warn(name, "RedisCluster is not in MULTI mode");
            return Ok(Zval::Bool(false));
        }
        let queue = std::mem::take(&mut self.php.queue);
        for q in &queue {
            let Some(n) = self.slots[q.slot] else { continue };
            if self.nodes[n].redis.mode != MULTI {
                continue;
            }
            // cluster_send_exec()
            let sent = self.send_slot(q.slot, &command(&[b"EXEC".to_vec()]), Some(b'*'));
            let len = if self.php.reply.first() == Some(&b'*') { atol(&self.php.reply[1..]) } else { 0 };
            self.php.multi_len.insert(q.slot, if len > 0 { 1 } else { -1 });
            if sent.is_none() {
                self.abort_exec(&queue);
                self.php.mode = ATOMIC;
                self.php.multi_len.clear();
                return Err(cluster_exc("Error processing EXEC across the cluster"));
            }
            self.nodes[n].redis.mode = ATOMIC;
            self.nodes[n].redis.watching = false;
        }
        let mut out = PhpArray::new();
        let mut acc = None;
        let mut ok = true;
        for q in &queue {
            if self.php.multi_len.get(&q.slot).copied().unwrap_or(0) > -1 {
                let Some(n) = self.slots[q.slot] else { continue };
                self.php.cmd_node = n;
                if self.check_response() < 0 {
                    ok = false;
                    break;
                }
                if let Some(v) = self.apply_cb(n, &q.cb, &mut acc)? {
                    out.push(v);
                }
            } else {
                out.push(Zval::Bool(false));
            }
        }
        self.php.mode = ATOMIC;
        self.php.multi_len.clear();
        Ok(if ok { Zval::Arr(out) } else { Zval::Bool(false) })
    }
}

impl Drop for RedisCluster {
    /// free_cluster_context(): the nodes' sockets are closed without a DISCARD
    fn drop(&mut self) {
        for n in self.nodes.iter_mut() {
            n.redis.mode = ATOMIC;
        }
    }
}
