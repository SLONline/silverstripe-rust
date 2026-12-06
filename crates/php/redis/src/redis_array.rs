//! `\RedisArray` (phpredis): client-side sharding over several \Redis. A key goes to the node
//! ra_find_node() picks: the CRC32 of the key (or of its `{hash tag}`, the text between the first '{' and
//! the next '}', even when empty), scaled to the number of nodes; with `consistent` the first of 160 MD5
//! points per host at or after the CRC32.

use crate::redis::{Auth, Redis};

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

/// \RedisArray
pub struct RedisArray {
    hosts: Vec<String>,
    nodes: Vec<Redis>,
    options: RedisArrayOptions,
    tcp_keepalive: Option<String>,
    continuum: Vec<(u32, usize)>,
}

/// ra_extract_key(): the hash tag, or the key
fn extract_key(key: &str) -> &str {
    let Some(start) = key.find('{') else {
        return key;
    };
    match key[start + 1..].find('}') {
        Some(len) => &key[start + 1..start + 1 + len],
        None => key,
    }
}

/// "host:port" / "tls://host:port" / "/unix/path" → (host, port) as phpredis' ra_load_hosts() splits them
fn split_host(h: &str) -> (String, u16) {
    if h.starts_with('/') {
        return (h.to_string(), 0);
    }
    let body = h.split_once("://").map_or(h, |(_, b)| b);
    match body.rfind(':') {
        Some(i) if !body[..i].ends_with(']') || body[..i].contains('[') => {
            let host_len = h.len() - body.len() + i;
            (h[..host_len].to_string(), body[i + 1..].parse().unwrap_or(6379))
        }
        _ => (h.to_string(), 6379),
    }
}

impl RedisArray {
    /// new RedisArray($hosts, $options): Err is the RedisArrayException / RedisException
    pub fn new(hosts: Vec<String>, options: RedisArrayOptions) -> Result<RedisArray, String> {
        if hosts.is_empty() {
            return Err("Invalid hosts array".into());
        }
        let nodes = hosts.iter().map(|_| Redis::new()).collect();
        let mut continuum = vec![];
        if options.consistent {
            use md5::{Digest, Md5};
            for (i, h) in hosts.iter().enumerate() {
                for j in 0..40u32 {
                    let d = Md5::digest(format!("{h}-{j}").as_bytes());
                    for k in 0..4 {
                        continuum.push((u32::from_le_bytes([d[k * 4], d[1 + k * 4], d[2 + k * 4], d[3 + k * 4]]), i));
                    }
                }
            }
            continuum.sort_by_key(|p| p.0);
        }
        let mut ra = RedisArray { hosts, nodes, options, tcp_keepalive: None, continuum };
        if !ra.options.lazy_connect {
            for i in 0..ra.hosts.len() {
                // a node that can't be reached fails on its first command
                let _ = ra.node(i);
            }
        }
        Ok(ra)
    }

    /// the index of the node of `key` (ra_find_node())
    pub fn target_index(&self, key: &str) -> usize {
        let hash = crc32fast::hash(extract_key(key).as_bytes());
        if self.options.consistent {
            let i = self.continuum.partition_point(|p| p.0 < hash);
            return self.continuum.get(i).unwrap_or(&self.continuum[0]).1;
        }
        (hash as u64 * self.hosts.len() as u64 / 0xffff_ffff) as usize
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
        if !self.nodes[i].is_connected() {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution() {
        assert_eq!(extract_key("a{user1}b"), "user1");
        assert_eq!(extract_key("a{}b"), "");
        assert_eq!(extract_key("a{b"), "a{b");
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
