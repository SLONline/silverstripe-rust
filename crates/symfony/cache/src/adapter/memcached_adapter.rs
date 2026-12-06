//! `Symfony\Component\Cache\Adapter\MemcachedAdapter`: createConnection() from DSNs, keys made legal
//! for memcached, values serialized by the DefaultMarshaller.

use std::marker::PhantomData;

use php_memcached::memcached::{self, DeleteResult, Value, OPT_LIBKETAMA_COMPATIBLE, OPT_PREFIX_KEY, OPT_SERIALIZER, RES_NOTFOUND, RES_SUCCESS};
use php_memcached::{Memcached, OptValue};

use super::abstract_adapter::{AbstractAdapter, Backend, SaveResult};
use crate::marshaller::default_marshaller::{CacheValue, DefaultMarshaller};
use crate::php_functions::{filter_bool, filter_int, filter_int_loose, parse_query, parse_url, rawurldecode};

/// We are replacing characters that are illegal in Memcached keys with reserved characters from
/// ItemInterface::RESERVED_CHARACTERS that are legal in Memcached.
const RESERVED_MEMCACHED: &[u8] = b" \n\r\t\x0b\x0c\0";
const RESERVED_PSR6: &[u8] = b"@()\\{}/";
const MAX_KEY_LENGTH: usize = 250;

/// a server of createConnection(): a DSN, or [host, port, weight]
#[derive(Clone, Debug, PartialEq)]
pub enum ServerSpec {
    /// A `memcached://` DSN.
    Dsn(String),
    /// `[$host, $port, $weight]`.
    Server(String, Option<u16>, u32),
}

/// an option of createConnection() (or of the DSN's query)
#[derive(Clone, Debug, PartialEq)]
pub enum OptionValue {
    /// A string option.
    Str(String),
    /// An int option.
    Int(i64),
    /// A bool option.
    Bool(bool),
}

/// The storage of MemcachedAdapter: a \Memcached client and the marshaller.
pub struct MemcachedBackend<V> {
    marshaller: DefaultMarshaller,
    client: Memcached,
    _v: PhantomData<V>,
}

/// MemcachedAdapter
pub type MemcachedAdapter<V> = AbstractAdapter<MemcachedBackend<V>>;

/// isSupported(): the memcached extension of this crate is 3.4.0
pub fn is_supported() -> bool {
    true
}

/// new MemcachedAdapter($client, $namespace, $defaultLifetime)
pub fn new<V: CacheValue>(client: Memcached, namespace: &str, default_lifetime: i64) -> Result<MemcachedAdapter<V>, String> {
    let opt = client.get_option(OPT_SERIALIZER).as_int();
    if opt != memcached::SERIALIZER_PHP && opt != memcached::SERIALIZER_IGBINARY {
        return Err("MemcachedAdapter: \"serializer\" option must be \"php\" or \"igbinary\".".into());
    }
    let prefix = match client.get_option(OPT_PREFIX_KEY) {
        OptValue::Str(s) => s.len(),
        _ => 0,
    };
    let max_id_length = MAX_KEY_LENGTH - prefix;
    let backend = MemcachedBackend { marshaller: DefaultMarshaller::new(), client, _v: PhantomData };
    let mut adapter = AbstractAdapter::new(backend, namespace, default_lifetime, Some(max_id_length))?;
    adapter.enable_versioning(true);
    Ok(adapter)
}

/// encodeKey($key)
pub fn encode_key(key: &str) -> String {
    let b: Vec<u8> = key.bytes().map(|c| RESERVED_MEMCACHED.iter().position(|r| *r == c).map(|i| RESERVED_PSR6[i]).unwrap_or(c)).collect();
    String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

impl<V: CacheValue> MemcachedBackend<V> {
    /// The \Memcached client.
    pub fn client(&mut self) -> &mut Memcached {
        &mut self.client
    }

    /// checkResultCode($result)
    fn check_result_code<T>(&self, result: T) -> Result<T, String> {
        let code = self.client.get_result_code();
        if code == RES_SUCCESS || code == RES_NOTFOUND {
            return Ok(result);
        }
        Err(format!("MemcachedAdapter client error: {}", self.client.get_result_message().to_lowercase()))
    }
}

/// a value of getMulti() as the string unmarshall() takes (the extension decodes typed items)
fn as_string(v: Value) -> Result<Vec<u8>, String> {
    Ok(match v {
        Value::Str(b) => b,
        Value::Long(i) => i.to_string().into_bytes(),
        Value::Bool(b) => if b { b"1".to_vec() } else { vec![] },
        Value::Double(d) => format!("{d}").into_bytes(),
        Value::Serialized(..) => return Err("DefaultMarshaller::unmarshall(): Argument #1 ($value) must be of type string".into()),
    })
}

impl<V: CacheValue> Backend for MemcachedBackend<V> {
    type Value = V;

    fn do_save(&mut self, values: &[(String, V)], lifetime: i64) -> Result<SaveResult, String> {
        let mut failed = vec![];
        let values = self.marshaller.marshall(values, &mut failed)?;
        if values.is_empty() {
            return Ok(SaveResult::Failed(failed));
        }
        let mut lifetime = lifetime;
        if lifetime != 0 && lifetime > 30 * 86400 {
            // memcached reads an expiration longer than 30 days as a Unix timestamp, which its text
            // protocol parses as a 32-bit signed integer
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
            lifetime = (lifetime + now).min(2147483647);
        }
        let encoded: Vec<(String, Vec<u8>)> = values.into_iter().map(|(k, v)| (encode_key(&k), v)).collect();
        let r = self.client.set_multi(&encoded, lifetime);
        Ok(if self.check_result_code(r)? { SaveResult::Failed(failed) } else { SaveResult::Bool(false) })
    }

    fn do_fetch(&mut self, ids: &[String]) -> Result<Vec<(String, V)>, String> {
        let encoded: Vec<String> = ids.iter().map(|i| encode_key(i)).collect();
        let r = self.client.get_multi(&encoded);
        let found = self.check_result_code(r)?.unwrap_or_default();
        let mut result = vec![];
        for (key, value) in found {
            // array_combine($encodedIds, $ids)
            let id = encoded.iter().rposition(|e| *e == key).map(|i| ids[i].clone()).unwrap_or(key);
            result.push((id, self.marshaller.unmarshall(&as_string(value)?)?));
        }
        Ok(result)
    }

    fn do_have(&mut self, id: &str) -> Result<bool, String> {
        if self.client.get(&encode_key(id)).is_some() {
            return Ok(true);
        }
        let success = self.client.get_result_code() == RES_SUCCESS;
        self.check_result_code(success)
    }

    fn do_delete(&mut self, ids: &[String]) -> Result<bool, String> {
        let mut ok = true;
        let encoded: Vec<String> = ids.iter().map(|i| encode_key(i)).collect();
        let r = self.client.delete_multi(&encoded);
        for (_, result) in self.check_result_code(r)? {
            // deleteMulti() gives true for a deleted key, which isn't RES_SUCCESS
            if result != DeleteResult::Code(RES_SUCCESS) && result != DeleteResult::Code(RES_NOTFOUND) {
                ok = false;
            }
        }
        Ok(ok)
    }

    fn do_clear(&mut self, namespace: &str) -> Result<bool, String> {
        Ok(namespace.is_empty() && self.client.flush(0))
    }
}

/// MemcachedAdapter::createConnection($servers, $options)
pub fn create_connection(servers: &[ServerSpec], options: &[(String, OptionValue)]) -> Result<Memcached, String> {
    let mut client = Memcached::new(options.iter().find(|(k, _)| k == "persistent_id").and_then(|(_, v)| if let OptionValue::Str(s) = v { Some(s.as_str()) } else { None }));
    let opt_str = |name: &str| options.iter().find(|(k, _)| k == name).map(|(_, v)| match v {
        OptionValue::Str(s) => s.clone(),
        OptionValue::Int(i) => i.to_string(),
        OptionValue::Bool(b) => if *b { "1".into() } else { String::new() },
    });
    let mut username = opt_str("username");
    let mut password = opt_str("password");
    let mut options: Vec<(String, OptionValue)> = options.to_vec();

    // parse any DSN in $servers
    let mut list: Vec<(usize, ServerSpec)> = servers.iter().cloned().enumerate().collect();
    let mut next_index = list.len();
    let mut i = 0;
    while i < list.len() {
        let ServerSpec::Dsn(dsn) = list[i].1.clone() else {
            i += 1;
            continue;
        };
        let Some(rest) = dsn.strip_prefix("memcached:") else {
            return Err("Invalid Memcached DSN: it does not start with \"memcached:\".".into());
        };
        // #^memcached:(//)?(?:([^@]*+)@)?#
        let (slashes, rest) = match rest.strip_prefix("//") {
            Some(r) => ("//", r),
            None => ("", rest),
        };
        let rest = match rest.find('@') {
            Some(at) => {
                let userinfo = &rest[..at];
                if !userinfo.is_empty() {
                    let (u, p) = match userinfo.split_once(':') {
                        Some((u, p)) => (u, Some(p)),
                        None => (userinfo, None),
                    };
                    username = Some(rawurldecode(u));
                    password = p.map(rawurldecode);
                }
                &rest[at + 1..]
            }
            None => rest,
        };
        let (host, port, path, query) = parse_url(&format!("file:{slashes}{rest}")).map_err(|_| "Invalid Memcached DSN.".to_string())?;
        let mut query_plain = vec![];
        let mut hosts: Vec<(String, u16, u32)> = vec![];
        if let Some(q) = &query {
            let (plain, query_hosts) = parse_query(q);
            if plain.iter().any(|(k, _)| k == "host") {
                return Err("Invalid Memcached DSN: query parameter \"host\" must be an array.".into());
            }
            for (h, weight) in query_hosts.unwrap_or_default() {
                let weight = filter_int_loose(&weight);
                match h.rfind(':') {
                    None => hosts.push((h.clone(), 11211, weight)),
                    Some(p) => hosts.push((h[..p].to_string(), filter_int_loose(&h[p + 1..]) as u16, weight)),
                }
            }
            query_plain = plain;
            if !hosts.is_empty() && host.is_none() && path.is_none() {
                list.remove(i);
                for h in hosts {
                    list.push((next_index, ServerSpec::Server(h.0, Some(h.1), h.2)));
                    next_index += 1;
                }
                continue;
            }
        }
        if host.is_none() && path.is_none() {
            return Err("Invalid Memcached DSN: missing host or path.".into());
        }
        let mut path = path;
        let mut weight = 0u32;
        if let Some(p) = &path {
            let digits: String = p.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
            if !digits.is_empty() && p[..p.len() - digits.len()].ends_with('/') {
                weight = filter_int_loose(&digits);
                path = Some(p[..p.len() - digits.len() - 1].to_string());
            }
        }
        let server_host = host.clone().or(path).unwrap_or_default();
        let server_port = match port {
            Some(p) => Some(p),
            None if host.is_some() => Some(11211),
            None => None,
        };
        if !query_plain.is_empty() {
            // $options = $query + $options
            let mut merged: Vec<(String, OptionValue)> = query_plain.iter().map(|(k, v)| (k.clone(), OptionValue::Str(v.clone()))).collect();
            for (k, v) in options {
                if !merged.iter().any(|(m, _)| *m == k) {
                    merged.push((k, v));
                }
            }
            options = merged;
        }
        list[i].1 = ServerSpec::Server(server_host, server_port, weight);
        for h in hosts {
            list.push((next_index, ServerSpec::Server(h.0, Some(h.1), h.2)));
            next_index += 1;
        }
        i += 1;
    }

    // set client's options
    options.retain(|(k, _)| !matches!(k.as_str(), "persistent_id" | "username" | "password" | "weight" | "lazy"));
    // array_change_key_case(CASE_UPPER): a later key wins
    let mut upper: Vec<(String, OptionValue)> = vec![];
    for (k, v) in options {
        let k = k.to_ascii_uppercase();
        match upper.iter_mut().find(|(u, _)| *u == k) {
            Some(e) => e.1 = v,
            None => upper.push((k, v)),
        }
    }
    client.set_option(memcached::OPT_BINARY_PROTOCOL, OptValue::Bool(true));
    client.set_option(memcached::OPT_NO_BLOCK, OptValue::Bool(true));
    client.set_option(memcached::OPT_TCP_NODELAY, OptValue::Bool(true));
    if !upper.iter().any(|(k, _)| k == "LIBKETAMA_COMPATIBLE" || k == &OPT_LIBKETAMA_COMPATIBLE.to_string()) {
        client.set_option(OPT_LIBKETAMA_COMPATIBLE, OptValue::Bool(true));
    }
    const BOOLEAN_OPTIONS: &[&str] = &[
        "AUTO_EJECT_HOSTS", "BINARY_PROTOCOL", "BUFFER_WRITES", "CACHE_LOOKUPS", "COMPRESSION", "HASH_WITH_PREFIX_KEY", "LIBKETAMA_COMPATIBLE",
        "NO_BLOCK", "NOREPLY", "RANDOMIZE_REPLICA_READ", "REMOVE_FAILED_SERVERS", "SORT_HOSTS", "TCP_KEEPALIVE", "TCP_NODELAY", "USE_UDP", "VERIFY_KEY",
    ];
    let constant_prefixes = [("COMPRESSION_TYPE", "COMPRESSION_"), ("LIBKETAMA_HASH", "HASH_")];
    let mut set: Vec<(i64, OptValue)> = vec![];
    for (name, value) in upper {
        // an int key (a Memcached::OPT_* constant) is kept as it is
        if let Ok(opt) = name.parse::<i64>() {
            set.push((opt, to_opt(&value)));
            continue;
        }
        let mut value = to_opt(&value);
        if name == "HASH" || name == "SERIALIZER" || name == "DISTRIBUTION" {
            let c = format!("{name}_{}", opt_string(&value).to_ascii_uppercase());
            value = OptValue::Int(memcached::constant(&c).ok_or_else(|| format!("Undefined constant Memcached::{c}"))?);
        } else if let (OptValue::Str(s), Some((_, prefix))) = (&value, constant_prefixes.iter().find(|(n, _)| *n == name)) {
            if let Some(c) = memcached::constant(&format!("{prefix}{}", s.to_ascii_uppercase())) {
                value = OptValue::Int(c);
            } else if memcached::constant(&format!("OPT_{name}")).is_some() {
                value = OptValue::Int(filter_int(s).ok_or_else(|| format!("Invalid Memcached DSN: parameter \"{}\" must be an integer.", name.to_lowercase()))?);
            }
        } else if let OptValue::Str(s) = &value {
            if name != "PREFIX_KEY" && memcached::constant(&format!("OPT_{name}")).is_some() {
                // ext-memcached reads the other options as integers, which turns strings like "true" into 0
                value = if BOOLEAN_OPTIONS.contains(&name.as_str()) {
                    OptValue::Bool(filter_bool(s).ok_or_else(|| format!("Invalid Memcached DSN: parameter \"{}\" must be a boolean.", name.to_lowercase()))?)
                } else {
                    OptValue::Int(filter_int(s).ok_or_else(|| format!("Invalid Memcached DSN: parameter \"{}\" must be an integer.", name.to_lowercase()))?)
                };
            }
        }
        if let Some(c) = memcached::constant(&format!("OPT_{name}")) {
            match set.iter_mut().find(|(o, _)| *o == c) {
                Some(e) => e.1 = value,
                None => set.push((c, value)),
            }
        }
    }
    if !set.iter().any(|(o, _)| *o == OPT_SERIALIZER) {
        set.push((OPT_SERIALIZER, OptValue::Int(memcached::SERIALIZER_PHP)));
    }
    for (o, v) in &set {
        if !client.set_option(*o, v.clone()) {
            return Err(format!("Memcached::setOptions(): invalid value for option {o}"));
        }
    }

    // set client's servers, taking care of persistent connections
    list.sort_by_key(|(i, _)| *i);
    let servers: Vec<(String, u16, u32)> = list
        .into_iter()
        .map(|(_, s)| match s {
            ServerSpec::Server(h, p, w) => (h, p.unwrap_or(0), w),
            ServerSpec::Dsn(d) => (d, 0, 0),
        })
        .collect();
    if !client.is_pristine() {
        // a persistent client keeps its servers unless they changed (weights aside)
        let old: Vec<(String, u16)> = client.get_server_list().into_iter().map(|(h, p, _)| (h, p)).collect();
        let new: Vec<(String, u16)> = servers.iter().map(|(h, p, _)| (h.clone(), *p)).collect();
        if old != new {
            client.reset_server_list();
            client.add_servers(&servers);
        }
    } else {
        client.add_servers(&servers);
    }

    if username.is_some() || password.is_some() {
        client.set_sasl_auth_data(&username.unwrap_or_default(), &password.unwrap_or_default());
    }

    Ok(client)
}

fn to_opt(v: &OptionValue) -> OptValue {
    match v {
        OptionValue::Str(s) => OptValue::Str(s.clone()),
        OptionValue::Int(i) => OptValue::Int(*i),
        OptionValue::Bool(b) => OptValue::Bool(*b),
    }
}

fn opt_string(v: &OptValue) -> String {
    match v {
        OptValue::Str(s) => s.clone(),
        OptValue::Int(i) => i.to_string(),
        OptValue::Bool(b) => if *b { "1".into() } else { String::new() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsn_parsing() {
        let c = create_connection(&[ServerSpec::Dsn("memcached://user:p%40ss@localhost:11222?weight=33&prefix_key=pf".into())], &[]).unwrap();
        assert_eq!(c.get_server_list(), vec![("localhost".into(), 11222, 1)]);
        assert_eq!(c.get_option(OPT_PREFIX_KEY), OptValue::Str("pf".into()));
        let c = create_connection(&[ServerSpec::Dsn("memcached:?host[a:1]=2&host[b]=3".into())], &[]).unwrap();
        assert_eq!(c.get_server_list(), vec![("a".into(), 1, 2), ("b".into(), 11211, 3)]);
        let c = create_connection(&[ServerSpec::Dsn("memcached:///var/run/m.sock/20".into())], &[]).unwrap();
        assert_eq!(c.get_server_list(), vec![("/var/run/m.sock".into(), 0, 20)]);
        assert!(create_connection(&[ServerSpec::Dsn("redis://x".into())], &[]).is_err());
        assert!(create_connection(&[ServerSpec::Dsn("memcached://h?tcp_nodelay=maybe".into())], &[]).is_err());
        assert_eq!(encode_key("a b\0c"), "a@b/c");
    }
}
