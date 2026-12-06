//! `\RedisCluster` (phpredis): the slot map of a Redis Cluster from CLUSTER SLOTS on the first seed that
//! answers (the seeds shuffled), a command for a key sent to the master of its slot (CRC16 of the key or
//! of its non-empty `{hash tag}`), MOVED (the map is updated) and ASK (ASKING first) redirections followed;
//! multi-key commands sent in batches of adjacent keys of one slot. [`RedisCluster::call_method`]
//! (crate::cluster_methods) runs its methods over PHP values.

use crate::redis::{Auth, Redis, Reply};
use crate::tls::SslOptions;

/// The number of hash slots of a Redis Cluster.
pub const SLOTS: usize = 16384;
/// RedisCluster::OPT_SLAVE_FAILOVER and its values
pub const OPT_SLAVE_FAILOVER: i64 = 5;
/// `\RedisCluster::FAILOVER_NONE`.
pub const FAILOVER_NONE: i64 = 0;
/// `\RedisCluster::FAILOVER_ERROR`.
pub const FAILOVER_ERROR: i64 = 1;
/// `\RedisCluster::FAILOVER_DISTRIBUTE`.
pub const FAILOVER_DISTRIBUTE: i64 = 2;
/// `\RedisCluster::FAILOVER_DISTRIBUTE_SLAVES`.
pub const FAILOVER_DISTRIBUTE_SLAVES: i64 = 3;

/// the redirections a command follows before phpredis gives up
const MAX_REDIRECTIONS: usize = 16;

/// crc16() of phpredis (CRC-16/XMODEM, as the Redis Cluster specification)
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// cluster_hash_key(): the slot of a key
pub fn key_slot(key: &[u8]) -> usize {
    let hashed = match key.iter().position(|&c| c == b'{') {
        Some(s) => match key[s + 1..].iter().position(|&c| c == b'}') {
            Some(0) | None => key,
            Some(len) => &key[s + 1..s + 1 + len],
        },
        None => key,
    };
    crc16(hashed) as usize & (SLOTS - 1)
}

/// the arguments of `new RedisCluster(null, $seeds, $timeout, $read_timeout, $persistent, $auth, $context)`
#[derive(Clone, Debug, Default)]
pub struct ClusterOptions {
    /// `$timeout`: the connection timeout in seconds.
    pub timeout: f64,
    /// `$read_timeout` in seconds.
    pub read_timeout: f64,
    /// `$auth`.
    pub auth: Option<Auth>,
    /// The `ssl` options of `$context`.
    pub ssl: Option<SslOptions>,
}

pub(crate) struct Node {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) redis: Redis,
    /// redisClusterNode->slot: the first slot of the node in CLUSTER SLOTS, the slot of the last
    /// MOVED to it
    pub(crate) slot: usize,
}

/// \RedisCluster
pub struct RedisCluster {
    pub(crate) options: ClusterOptions,
    pub(crate) tls: bool,
    pub(crate) nodes: Vec<Node>,
    /// the masters in the order of CLUSTER SLOTS (indexes in `nodes`)
    pub(crate) masters: Vec<usize>,
    pub(crate) slots: Vec<Option<usize>>,
    pub(crate) prefix: String,
    pub(crate) options_set: Vec<(i64, String)>,
    /// the state of the PHP-value API (crate::cluster_methods)
    pub(crate) php: crate::cluster_methods::State,
}

fn split_seed(seed: &str) -> (String, u16) {
    match seed.rfind(':') {
        Some(i) => (seed[..i].to_string(), seed[i + 1..].parse().unwrap_or(0)),
        None => (seed.to_string(), 0),
    }
}

fn bulk_str(r: &Reply) -> Option<String> {
    match r {
        Reply::Bulk(Some(b)) => Some(String::from_utf8_lossy(b).into_owned()),
        Reply::Status(s) => Some(s.clone()),
        _ => None,
    }
}

impl RedisCluster {
    /// new RedisCluster(null, $seeds, …): Err is the RedisClusterException
    pub fn new(seeds: &[String], options: ClusterOptions) -> Result<RedisCluster, String> {
        if seeds.is_empty() {
            return Err("Must pass seeds".into());
        }
        let tls = seeds.iter().any(|s| s.starts_with("tls://") || s.starts_with("ssl://"));
        let mut cluster = RedisCluster { options, tls, nodes: vec![], masters: vec![], slots: vec![None; SLOTS], prefix: String::new(), options_set: vec![], php: Default::default() };
        // cluster_init_seeds(): the seeds in a random order
        let mut order: Vec<&String> = seeds.iter().collect();
        let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        for i in (1..order.len()).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            order.swap(i, (x % (i as u64 + 1)) as usize);
        }
        for seed in order {
            let (host, port) = split_seed(seed);
            let mut redis = Redis::new();
            if cluster.connect(&mut redis, &host, port).is_err() {
                continue;
            }
            if let Ok(Reply::Array(Some(ranges))) = redis.call(vec![b"CLUSTER".to_vec(), b"SLOTS".to_vec()]) {
                if cluster.map_slots(&ranges) {
                    return Ok(cluster);
                }
            }
        }
        Err("Couldn't map cluster keyspace using any provided seed".into())
    }

    fn connect(&self, redis: &mut Redis, host: &str, port: u16) -> Result<(), String> {
        let o = &self.options;
        let empty = vec![];
        let ssl = o.ssl.as_ref().or(self.tls.then_some(&empty));
        let host = match host.split_once("://") {
            Some((_, h)) if ssl.is_some() => format!("tls://{h}"),
            _ if ssl.is_some() => format!("tls://{host}"),
            _ => host.to_string(),
        };
        redis.connect_with(&host, port, o.timeout, o.read_timeout, o.auth.as_ref(), ssl)?;
        for (k, v) in &self.options_set {
            redis.set_option(*k, v);
        }
        Ok(())
    }

    /// the index of the node host:port, added when new
    fn node_index(&mut self, host: &str, port: u16) -> usize {
        let host = host.split_once("://").map_or(host, |(_, h)| h);
        match self.nodes.iter().position(|n| n.host == host && n.port == port) {
            Some(i) => i,
            None => {
                self.nodes.push(Node { host: host.to_string(), port, redis: Redis::new(), slot: 0 });
                self.nodes.len() - 1
            }
        }
    }

    /// cluster_map_slots(): the master of every slot range; false unless all slots are covered
    fn map_slots(&mut self, ranges: &[Reply]) -> bool {
        for r in ranges {
            let Reply::Array(Some(parts)) = r else { return false };
            let (Some(Reply::Int(start)), Some(Reply::Int(end)), Some(Reply::Array(Some(master)))) = (parts.first(), parts.get(1), parts.get(2)) else {
                return false;
            };
            let (Some(host), Some(Reply::Int(port))) = (master.first().and_then(bulk_str), master.get(1)) else {
                return false;
            };
            let i = self.node_index(&host, *port as u16);
            if !self.masters.contains(&i) {
                self.masters.push(i);
            }
            for s in *start as usize..=(*end as usize).min(SLOTS - 1) {
                self.slots[s] = Some(i);
            }
        }
        self.slots.iter().all(Option::is_some)
    }

    fn node_redis(&mut self, i: usize) -> Result<&mut Redis, String> {
        if !self.nodes[i].redis.is_connected() {
            let (host, port) = (self.nodes[i].host.clone(), self.nodes[i].port);
            let mut redis = std::mem::take(&mut self.nodes[i].redis);
            let r = self.connect(&mut redis, &host, port);
            self.nodes[i].redis = redis;
            r?;
        }
        Ok(&mut self.nodes[i].redis)
    }

    /// a command to the master of `slot`, following MOVED / ASK
    pub fn call_slot(&mut self, slot: usize, args: Vec<Vec<u8>>) -> Result<Reply, String> {
        let mut node = self.slots[slot].ok_or("Couldn't find a node for the slot")?;
        let mut asking = false;
        for _ in 0..MAX_REDIRECTIONS {
            let redis = self.node_redis(node)?;
            if asking {
                redis.call(vec![b"ASKING".to_vec()])?;
            }
            let reply = redis.call(args.clone())?;
            let Reply::Error(e) = &reply else {
                return Ok(reply);
            };
            let mut words = e.split(' ');
            let (kind, s, addr) = (words.next(), words.next().and_then(|s| s.parse::<usize>().ok()), words.next());
            let (Some(kind @ ("MOVED" | "ASK")), Some(s), Some(addr)) = (kind, s, addr) else {
                return Ok(reply);
            };
            let (host, port) = split_seed(addr);
            let target = self.node_index(&host, port);
            if kind == "MOVED" {
                self.slots[s.min(SLOTS - 1)] = Some(target);
                if !self.masters.contains(&target) {
                    self.masters.push(target);
                }
                asking = false;
            } else {
                asking = true;
            }
            node = target;
        }
        Err("Timed out attempting to find data in the correct node!".into())
    }

    fn key(&self, k: &str) -> Vec<u8> {
        format!("{}{k}", self.prefix).into_bytes()
    }

    /// a single-key command
    pub fn call_key(&mut self, cmd: &str, key: &str, rest: Vec<Vec<u8>>) -> Result<Reply, String> {
        let k = self.key(key);
        let slot = key_slot(&k);
        let mut args = vec![cmd.as_bytes().to_vec(), k];
        args.extend(rest);
        self.call_slot(slot, args)
    }

    /// the batches of a multi-key command: adjacent keys of one slot
    fn batches(&self, keys: &[String]) -> Vec<(usize, Vec<Vec<u8>>)> {
        let mut out: Vec<(usize, Vec<Vec<u8>>)> = vec![];
        for k in keys {
            let k = self.key(k);
            let slot = key_slot(&k);
            match out.last_mut() {
                Some((s, ks)) if *s == slot => ks.push(k),
                _ => out.push((slot, vec![k])),
            }
        }
        out
    }

    /// mget($keys): None is false
    pub fn mget(&mut self, keys: &[String]) -> Result<Option<Vec<Option<Vec<u8>>>>, String> {
        let mut out = vec![];
        for (slot, ks) in self.batches(keys) {
            let mut args = vec![b"MGET".to_vec()];
            args.extend(ks);
            match self.call_slot(slot, args)? {
                Reply::Array(Some(items)) => out.extend(items.into_iter().map(|i| if let Reply::Bulk(b) = i { b } else { None })),
                _ => return Ok(None),
            }
        }
        Ok(Some(out))
    }

    fn del_like(&mut self, cmd: &str, keys: &[String]) -> Result<Option<i64>, String> {
        let mut total = 0;
        for (slot, ks) in self.batches(keys) {
            let mut args = vec![cmd.as_bytes().to_vec()];
            args.extend(ks);
            match self.call_slot(slot, args)? {
                Reply::Int(i) => total += i,
                _ => return Ok(None),
            }
        }
        Ok(Some(total))
    }

    /// del($keys): None is false
    pub fn del(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like("DEL", keys)
    }

    /// unlink($keys)
    pub fn unlink(&mut self, keys: &[String]) -> Result<Option<i64>, String> {
        self.del_like("UNLINK", keys)
    }

    /// exists($key)
    pub fn exists(&mut self, key: &str) -> Result<i64, String> {
        Ok(match self.call_key("EXISTS", key, vec![])? {
            Reply::Int(i) => i,
            _ => 0,
        })
    }

    /// set($key, $value)
    pub fn set(&mut self, key: &str, value: &[u8]) -> Result<Reply, String> {
        self.call_key("SET", key, vec![value.to_vec()])
    }

    /// setEx($key, $ttl, $value)
    pub fn set_ex(&mut self, key: &str, ttl: i64, value: &[u8]) -> Result<Reply, String> {
        self.call_key("SETEX", key, vec![ttl.to_string().into_bytes(), value.to_vec()])
    }

    /// _masters(): [host, port] of every master
    pub fn masters(&self) -> Vec<(String, u16)> {
        self.masters.iter().map(|&i| (self.nodes[i].host.clone(), self.nodes[i].port)).collect()
    }

    /// the \\Redis of a master [host, port]
    pub fn master_redis(&mut self, node: &(String, u16)) -> Result<&mut Redis, String> {
        let i = self.nodes.iter().position(|n| n.host == node.0 && n.port == node.1).ok_or_else(|| format!("Unknown node {}:{}", node.0, node.1))?;
        self.node_redis(i)
    }

    /// scan(&$it, [$host, $port], $pattern, $count)
    pub fn scan(&mut self, cursor: &mut Option<String>, node: &(String, u16), pattern: &str, count: i64) -> Result<Option<Vec<String>>, String> {
        self.master_redis(node)?.scan(cursor, pattern, count)
    }

    /// info([$host, $port], $section)
    pub fn info(&mut self, node: &(String, u16), section: &str) -> Result<Option<std::collections::HashMap<String, String>>, String> {
        self.master_redis(node)?.info(section)
    }

    /// flushDb([$host, $port])
    pub fn flush_db(&mut self, node: &(String, u16)) -> Result<bool, String> {
        self.master_redis(node)?.flush_db()
    }

    /// getOption($option)
    pub fn get_option(&self, option: i64) -> Option<String> {
        match option {
            crate::redis::OPT_PREFIX => (!self.prefix.is_empty()).then(|| self.prefix.clone()),
            o => self.options_set.iter().find(|(k, _)| *k == o).map(|(_, v)| v.clone()),
        }
    }

    /// setOption($option, $value)
    pub fn set_option(&mut self, option: i64, value: &str) -> bool {
        if option == crate::redis::OPT_PREFIX {
            self.prefix = value.to_string();
            return true;
        }
        self.options_set.retain(|(k, _)| *k != option);
        self.options_set.push((option, value.to_string()));
        if option != OPT_SLAVE_FAILOVER {
            for n in self.nodes.iter_mut() {
                n.redis.set_option(option, value);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots() {
        assert_eq!(crc16(b"123456789"), 0x31c3);
        assert_eq!(key_slot(b"foo"), 12182);
        assert_eq!(key_slot(b"{user1000}.following"), key_slot(b"{user1000}.followers"));
        assert_eq!(key_slot(b"foo{}{bar}"), crc16(b"foo{}{bar}") as usize & 16383);
        assert_eq!(key_slot(b"foo{{bar}}zap"), crc16(b"{bar") as usize & 16383);
    }
}
