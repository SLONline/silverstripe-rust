//! Compares the server choice, flags and payload of every value with what PHP's memcached extension
//! stored on the fake servers (tools/fake-servers/memcached.py), from a fixture written by the PHP
//! script tools/fake-servers/memcached-fixture.php: MEMC_FIXTURE=<json> cargo test -- --ignored

use php_memcached::memcached::{OPT_BINARY_PROTOCOL, OPT_LIBKETAMA_COMPATIBLE, OPT_NO_BLOCK, OPT_SERIALIZER, OPT_TCP_NODELAY, SERIALIZER_PHP};
use php_memcached::{Memcached, OptValue};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// the servers of the fixture's DSNs (memcached:?host[h:p]=w&… or memcached://h:p)
fn servers(dsn: &str) -> Vec<(String, u16, u32)> {
    if let Some(h) = dsn.strip_prefix("memcached://") {
        let h = h.split('?').next().unwrap();
        let (host, port) = h.rsplit_once(':').unwrap();
        return vec![(host.into(), port.parse().unwrap(), 0)];
    }
    dsn.split('?').nth(1).unwrap().split('&').map(|p| {
        let p = p.strip_prefix("host[").unwrap();
        let (hp, w) = p.split_once(']').unwrap();
        let (host, port) = hp.rsplit_once(':').unwrap();
        (host.into(), port.parse().unwrap(), w.trim_start_matches('=').parse().unwrap_or(0))
    }).collect()
}

#[test]
#[ignore]
fn same_server_flags_and_payload_as_php() {
    let path = std::env::var("MEMC_FIXTURE").expect("MEMC_FIXTURE");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut diffs = 0;
    for row in &rows {
        let dsn = row["dsn"].as_str().unwrap();
        let servers = servers(dsn);
        let mut m = Memcached::new(None);
        for (o, v) in [(OPT_BINARY_PROTOCOL, true), (OPT_NO_BLOCK, true), (OPT_TCP_NODELAY, true), (OPT_LIBKETAMA_COMPATIBLE, true)] {
            m.set_option(o, OptValue::Bool(v));
        }
        m.set_option(OPT_SERIALIZER, OptValue::Int(SERIALIZER_PHP));
        // the options of a memcached:// DSN (MemcachedAdapter: compression_type, compression_level)
        if let Some(query) = dsn.strip_prefix("memcached://").and_then(|d| d.split_once('?')).map(|(_, q)| q) {
            for (k, v) in query.split('&').filter_map(|p| p.split_once('=')) {
                match k {
                    "compression_type" => m.set_option(php_memcached::memcached::OPT_COMPRESSION_TYPE, OptValue::Int(php_memcached::memcached::constant(&format!("COMPRESSION_{}", v.to_uppercase())).unwrap())),
                    "compression_level" => m.set_option(php_memcached::memcached::OPT_COMPRESSION_LEVEL, OptValue::Int(v.parse().unwrap())),
                    other => panic!("DSN option {other}"),
                };
            }
        }
        m.add_servers(&servers);
        let key = row["key"].as_str().unwrap();
        let value = hex(row["value"].as_str().unwrap());
        let port = servers[m.debug_server_index(key)].1;
        let (payload, flags) = m.debug_payload(&value);
        let ok = port as u64 == row["port"].as_u64().unwrap() && flags as u64 == row["flags"].as_u64().unwrap() && payload == hex(row["payload"].as_str().unwrap());
        if !ok {
            diffs += 1;
            if diffs < 10 {
                eprintln!("{} {key}: port {port} vs {}, flags {flags} vs {}, payload {} vs {} bytes", row["config"], row["port"], row["flags"], payload.len(), row["payload"].as_str().unwrap().len() / 2);
            }
        }
    }
    eprintln!("{} values, {diffs} diffs", rows.len());
    assert_eq!(diffs, 0);
}

// ---- the operations of tools/fake-servers/memcached-ops.php ----

use php_memcached::memcached::{DeleteResult, Extended, PhpSerialize, StatValue, Value, Zval};
use serde_json::{json, Value as Json};

/// a non scalar value with the serializations PHP made of it
struct Serialized {
    php: Vec<u8>,
    igbinary: Vec<u8>,
    json: Vec<u8>,
}

impl PhpSerialize for Serialized {
    fn php_serialize(&self) -> Option<Vec<u8>> {
        Some(self.php.clone())
    }
    fn igbinary_serialize(&self) -> Option<Vec<u8>> {
        Some(self.igbinary.clone())
    }
    fn json_encode(&self) -> Option<Vec<u8>> {
        Some(self.json.clone())
    }
}

/// a stored value of the fixture
enum Stored {
    Str(Vec<u8>),
    Long(i64),
    Double(f64),
    Bool(bool),
    Other(Serialized),
}

impl Stored {
    fn zval(&self) -> Zval<'_> {
        match self {
            Stored::Str(s) => Zval::Str(s),
            Stored::Long(l) => Zval::Long(*l),
            Stored::Double(d) => Zval::Double(*d),
            Stored::Bool(b) => Zval::Bool(*b),
            Stored::Other(o) => Zval::Other(o),
        }
    }
}

fn parse_double(s: &str) -> f64 {
    match s {
        "NAN" => f64::NAN,
        "INF" => f64::INFINITY,
        "-INF" => f64::NEG_INFINITY,
        s => s.parse().unwrap(),
    }
}

fn stored(enc: &Json, ser: Option<&Json>) -> Stored {
    if let Some(s) = enc.get("s") {
        return Stored::Str(hex(s.as_str().unwrap()));
    }
    if let Some(i) = enc.get("i") {
        return Stored::Long(i.as_i64().unwrap());
    }
    if let Some(d) = enc.get("d") {
        return Stored::Double(parse_double(d.as_str().unwrap()));
    }
    if let Some(b) = enc.get("b") {
        return Stored::Bool(b.as_bool().unwrap());
    }
    let ser = ser.unwrap();
    let h = |k: &str| hex(ser[k].as_str().unwrap());
    Stored::Other(Serialized { php: h("php"), igbinary: h("igbinary"), json: h("json") })
}

/// var_export() of a float
fn var_export_double(d: f64) -> String {
    if d.is_nan() {
        return "NAN".into();
    }
    if d.is_infinite() {
        return if d > 0.0 { "INF" } else { "-INF" }.into();
    }
    let e = format!("{:e}", d.abs());
    let (mantissa, exp) = e.split_once('e').unwrap();
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let decpt = exp.parse::<i32>().unwrap() + 1;
    let sign = if d.is_sign_negative() { "-" } else { "" };
    if decpt < -3 || decpt > 17 {
        let frac = if digits.len() > 1 { &digits[1..] } else { "0" };
        let x = decpt - 1;
        return format!("{sign}{}.{frac}E{}{}", &digits[..1], if x < 0 { '-' } else { '+' }, x.abs());
    }
    let s = if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat((-decpt) as usize))
    } else if digits.len() as i32 <= decpt {
        format!("{digits}{}.0", "0".repeat((decpt - digits.len() as i32) as usize))
    } else {
        format!("{}.{}", &digits[..decpt as usize], &digits[decpt as usize..])
    };
    format!("{sign}{s}")
}

fn enc_value(v: &Value) -> Json {
    match v {
        Value::Str(s) => json!({"s": s.iter().map(|b| format!("{b:02x}")).collect::<String>()}),
        Value::Long(l) => json!({"i": l}),
        Value::Double(d) => json!({"d": var_export_double(*d)}),
        Value::Bool(b) => json!({"b": b}),
        Value::Serialized(..) => json!({"ser": 1}),
    }
}

/// encdeep() of an array of keys and values
fn enc_pairs(pairs: Vec<(String, Json)>) -> Json {
    json!({"a": pairs.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()})
}

fn enc_str(s: &str) -> Json {
    json!({"s": s.bytes().map(|b| format!("{b:02x}")).collect::<String>()})
}

fn enc_items(items: Option<Vec<(String, Value)>>) -> Json {
    match items {
        Some(items) => enc_pairs(items.into_iter().map(|(k, v)| (k, enc_value(&v))).collect()),
        None => json!({"b": false}),
    }
}

fn enc_deleted(r: Vec<(String, DeleteResult)>) -> Json {
    enc_pairs(
        r.into_iter()
            .map(|(k, r)| {
                (
                    k,
                    match r {
                        DeleteResult::True => json!({"b": true}),
                        DeleteResult::Code(c) => json!({"i": c}),
                    },
                )
            })
            .collect(),
    )
}

/// a bool, or null (None)
fn enc_opt_bool(b: Option<bool>) -> Json {
    match b {
        Some(b) => json!({"b": b}),
        None => json!({"n": null}),
    }
}

fn enc_ext(e: &Extended) -> Json {
    json!({"ext": [enc_value(&e.value), e.flags]})
}

fn stats_json(stats: &[(String, Vec<(String, StatValue)>)]) -> Json {
    let mut out = serde_json::Map::new();
    for (server, values) in stats {
        let mut m = serde_json::Map::new();
        for (k, v) in values {
            m.insert(
                k.clone(),
                match v {
                    StatValue::Long(l) => json!(["integer", l]),
                    StatValue::Double(d) => json!(["double", d]),
                    StatValue::Str(s) => json!(["string", s]),
                },
            );
        }
        // json_encode() of an empty PHP array is []
        out.insert(server.clone(), if m.is_empty() { json!([]) } else { Json::Object(m) });
    }
    if out.is_empty() {
        return json!([]);
    }
    Json::Object(out)
}

fn opt_value(v: &Json) -> OptValue {
    match v {
        Json::Bool(b) => OptValue::Bool(*b),
        Json::Number(n) => OptValue::Int(n.as_i64().unwrap()),
        Json::String(s) => OptValue::Str(s.clone()),
        _ => panic!("option {v}"),
    }
}

/// the requests the fake servers logged since the last call (MEMC_LOG), sorted by server as the PHP
/// script sorts them; None without a log
fn wire() -> Option<Json> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static OFFSET: AtomicU64 = AtomicU64::new(0);
    let path = std::env::var("MEMC_LOG").ok()?;
    // as long as the PHP script waits for the servers to log, then until they stopped logging (a
    // loaded machine logs late)
    std::thread::sleep(std::time::Duration::from_millis(20));
    let mut size = u64::MAX;
    for _ in 0..50 {
        let now = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if now == size {
            break;
        }
        size = now;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let data = std::fs::read(&path).unwrap_or_default();
    let start = (OFFSET.load(Ordering::SeqCst) as usize).min(data.len());
    OFFSET.store(data.len() as u64, Ordering::SeqCst);
    let mut lines: Vec<Json> = String::from_utf8_lossy(&data[start..])
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let j: Json = serde_json::from_str(l).unwrap();
            json!([j["port"], j["op"], j["key"], j["args"]])
        })
        .collect();
    lines.sort_by_key(|l| l[0].as_u64());
    Some(Json::Array(lines))
}

/// the CAS tokens of "cas" requests differ between the runs (the fake server counts on)
fn without_cas_tokens(mut wire: Json) -> Json {
    for l in wire.as_array_mut().into_iter().flatten() {
        if l[1] == "tcas" {
            let args = l[3].as_str().unwrap_or_default();
            let mut parts: Vec<&str> = args.split(' ').collect();
            if parts.len() > 5 || (parts.len() == 5 && parts[4] != "noreply") {
                parts[4] = "CAS";
            }
            l[3] = json!(parts.join(" "));
        }
    }
    wire
}

/// the ports of the fixture's fake servers
fn ports(fixture: &Json) -> Vec<u16> {
    match fixture["ports"].as_array() {
        Some(p) => p.iter().map(|p| p.as_u64().unwrap() as u16).collect(),
        None => vec![21211, 21212],
    }
}

fn dump(port: u16) -> Json {
    use std::io::{BufRead, BufReader, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"stats dump\r\n").unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

/// the uptime of the fake servers differs between the runs
fn without_uptime(mut v: Json) -> Json {
    if let Json::Object(servers) = &mut v {
        for s in servers.values_mut() {
            if let Json::Object(m) = s {
                m.remove("uptime");
            }
        }
    }
    v
}

#[test]
#[ignore]
fn same_ops_as_php() {
    let strings = |v: &Json| -> Vec<String> { v.as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect() };
    let lit = |v: &Json| -> Vec<u8> {
        match stored(v, None) {
            Stored::Str(s) => s,
            _ => panic!("a string literal"),
        }
    };
    let path = std::env::var("MEMC_OPS").expect("MEMC_OPS");
    let fixture: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let values: Vec<(String, Stored)> = fixture["values"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), stored(&v["v"], Some(v))))
        .collect();
    let value = |name: &str| &values.iter().find(|(k, _)| k == name).unwrap().1;
    let ports = ports(&fixture);
    let (mut ok, mut diffs) = (0, 0);
    for config in fixture["configs"].as_array().unwrap() {
        let name = config["name"].as_str().unwrap();
        let mut m = Memcached::new(None);
        m.add_server("127.0.0.1", ports[0], 0);
        m.add_server("127.0.0.1", ports[1], 0);
        for o in config["options"].as_array().unwrap() {
            m.set_option(o[0].as_i64().unwrap(), opt_value(&o[1]));
        }
        m.flush(0);
        wire();
        let mut last_cas = 0;
        let mut bykey_cas = 0;
        for expected in config["ops"].as_array().unwrap() {
            let op = &expected["op"];
            let a = |i: usize| op[i].as_str().unwrap_or("");
            let got = match a(0) {
                "set" => json!({"b": m.set_value(a(1), value(a(2)).zval(), op[3].as_i64().unwrap())}),
                "setlit" => {
                    let v = stored(&op[2], None);
                    json!({"b": m.set_value(a(1), v.zval(), op[3].as_i64().unwrap())})
                }
                "get" => m.get(a(1)).map(|v| enc_value(&v)).unwrap_or(json!({"b": false})),
                "getext" => match m.get_extended(a(1)) {
                    Some(e) => {
                        last_cas = e.cas;
                        enc_ext(&e)
                    }
                    None => json!({"b": false}),
                },
                // the first getMulti as "ser", the later ones with their items
                "getmulti" if expected["ret"].get("ser").is_some() => match m.get_multi(&strings(&op[1])) {
                    Some(_) => json!({"ser": 1}),
                    None => json!({"b": false}),
                },
                "getmulti" => enc_items(m.get_multi(&strings(&op[1]))),
                "incr" | "decr" => {
                    let initial = op[3].as_i64();
                    let r = if a(0) == "incr" {
                        m.increment(a(1), op[2].as_i64().unwrap(), initial, op[4].as_i64().unwrap())
                    } else {
                        m.decrement(a(1), op[2].as_i64().unwrap(), initial, op[4].as_i64().unwrap())
                    };
                    r.map(|v| json!({"i": v})).unwrap_or(json!({"b": false}))
                }
                "touch" => json!({"b": m.touch(a(1), op[2].as_i64().unwrap())}),
                "cas" => {
                    let token = if a(1) == "last" { last_cas } else { 0 };
                    let v = stored(&op[3], None);
                    json!({"b": m.cas(token, a(2), v.zval(), op[4].as_i64().unwrap())})
                }
                "delete" => json!({"b": m.delete(a(1))}),
                "option" => json!({"b": m.set_option(op[1].as_i64().unwrap(), OptValue::Int(op[2].as_i64().unwrap()))}),
                "getoption" => match m.get_option(op[1].as_i64().unwrap()) {
                    OptValue::Int(i) => json!({"i": i}),
                    OptValue::Bool(b) => json!({"b": b}),
                    OptValue::Str(s) => json!({"s": s.bytes().map(|b| format!("{b:02x}")).collect::<String>()}),
                },
                "stats" => {
                    let args = op[1].as_str();
                    match m.get_stats(args) {
                        Some(s) => stats_json(&s),
                        None => json!(false),
                    }
                }
                "add" => json!({"b": m.add(a(1), value(a(2)).zval(), op[3].as_i64().unwrap())}),
                "replace" => json!({"b": m.replace(a(1), value(a(2)).zval(), op[3].as_i64().unwrap())}),
                "append" => enc_opt_bool(m.append(a(1), &lit(&op[2]))),
                "prepend" => enc_opt_bool(m.prepend(a(1), &lit(&op[2]))),
                "setbykey" => json!({"b": m.set_by_key(a(1), a(2), value(a(3)).zval(), op[4].as_i64().unwrap())}),
                "addbykey" => json!({"b": m.add_by_key(a(1), a(2), value(a(3)).zval(), op[4].as_i64().unwrap())}),
                "replacebykey" => json!({"b": m.replace_by_key(a(1), a(2), value(a(3)).zval(), op[4].as_i64().unwrap())}),
                "appendbykey" => enc_opt_bool(m.append_by_key(a(1), a(2), &lit(&op[3]))),
                "prependbykey" => enc_opt_bool(m.prepend_by_key(a(1), a(2), &lit(&op[3]))),
                "touchbykey" => json!({"b": m.touch_by_key(a(1), a(2), op[3].as_i64().unwrap())}),
                "getbykey" => m.get_by_key(a(1), a(2)).map(|v| enc_value(&v)).unwrap_or(json!({"b": false})),
                "incrbykey" | "decrbykey" => {
                    let initial = op[4].as_i64();
                    let r = if a(0) == "incrbykey" {
                        m.increment_by_key(a(1), a(2), op[3].as_i64().unwrap(), initial, op[5].as_i64().unwrap())
                    } else {
                        m.decrement_by_key(a(1), a(2), op[3].as_i64().unwrap(), initial, op[5].as_i64().unwrap())
                    };
                    r.map(|v| json!({"i": v})).unwrap_or(json!({"b": false}))
                }
                "casbykey" => {
                    if bykey_cas == 0 {
                        bykey_cas = m.get_by_key_extended(a(2), a(3)).map(|e| e.cas).unwrap_or(0);
                    }
                    let v = stored(&op[4], None);
                    json!({"b": m.cas_by_key(bykey_cas, a(2), a(3), v.zval(), op[5].as_i64().unwrap())})
                }
                "getmultibykey" => enc_items(m.get_multi_by_key(a(1), &strings(&op[2]))),
                "setmultibykey" | "setmulti" => {
                    let lits: Vec<(String, Stored)> = op[if a(0) == "setmulti" { 1 } else { 2 }]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|p| (p[0].as_str().unwrap().to_string(), stored(&p[1], None)))
                        .collect();
                    let items: Vec<(String, Zval)> = lits.iter().map(|(k, v)| (k.clone(), v.zval())).collect();
                    if a(0) == "setmulti" {
                        json!({"b": m.set_multi_values(&items, op[2].as_i64().unwrap())})
                    } else {
                        json!({"b": m.set_multi_by_key(a(1), &items, op[3].as_i64().unwrap())})
                    }
                }
                "deletemultibykey" => enc_deleted(m.delete_multi_by_key(a(1), &strings(&op[2]), op[3].as_i64().unwrap())),
                "deletemulti" => enc_deleted(m.delete_multi_time(&strings(&op[1]), op[2].as_i64().unwrap())),
                "deletebykey" => json!({"b": m.delete_by_key(a(1), a(2), op[3].as_i64().unwrap())}),
                "deletetime" => json!({"b": m.delete_time(a(1), op[2].as_i64().unwrap())}),
                "getserverbykey" => match m.get_server_by_key(a(1)) {
                    Some((host, port, weight)) => enc_pairs(vec![("host".into(), enc_str(&host)), ("port".into(), json!({"i": port})), ("weight".into(), json!({"i": weight}))]),
                    None => json!({"b": false}),
                },
                "getversion" => match m.get_version() {
                    Some(v) => enc_pairs(v.into_iter().map(|(k, v)| (k, enc_str(&v))).collect()),
                    None => json!({"b": false}),
                },
                "checkkey" => json!({"b": m.check_key_valid(a(1))}),
                "quit" => json!({"b": m.quit()}),
                other => panic!("op {other}"),
            };
            let (mut exp_ret, mut got_ret) = if a(0) == "stats" { (without_uptime(expected["ret"].clone()), without_uptime(got)) } else { (expected["ret"].clone(), got) };
            // the items of several servers come in the order the servers answer (libmemcached polls
            // them, the first server in order with data wins): compared by key
            if a(0) == "getmulti" {
                for r in [&mut exp_ret, &mut got_ret] {
                    if let Some(items) = r.get_mut("a").and_then(Json::as_array_mut) {
                        items.sort_by(|x, y| x[0].as_str().cmp(&y[0].as_str()));
                    }
                }
            }
            let same = exp_ret == got_ret && expected["code"].as_i64() == Some(m.get_result_code() as i64) && expected["msg"].as_str() == Some(m.get_result_message().as_str());
            if same {
                ok += 1;
            } else {
                diffs += 1;
                let s = |v: &Json| v.to_string().chars().take(200).collect::<String>();
                eprintln!("{name} {op}: php {} {} / rust {} {}", s(&exp_ret), expected["code"], s(&got_ret), m.get_result_code());
            }
            // the requests sent (where the fixture has them)
            let got_wire = wire();
            if let (Some(e), Some(g)) = (expected.get("wire").filter(|w| !w.is_null()), got_wire) {
                let (e, g) = (without_cas_tokens(e.clone()), without_cas_tokens(g));
                if e == g {
                    ok += 1;
                } else {
                    diffs += 1;
                    eprintln!("{name} {op} wire: php {} / rust {}", e.to_string().chars().take(300).collect::<String>(), g.to_string().chars().take(300).collect::<String>());
                }
            }
        }
        // what was stored: server, flags, payload, whether it expires
        let mut got = serde_json::Map::new();
        for port in ports.iter().copied() {
            for (k, it) in dump(port).as_object().unwrap() {
                got.insert(k.clone(), json!([port, it[0], it[1], it[2].as_f64().unwrap() > 0.0]));
            }
        }
        let expected = config["stored"].as_object().unwrap();
        for (k, e) in expected {
            if got.get(k) == Some(e) {
                ok += 1;
            } else {
                diffs += 1;
                eprintln!("{name} stored {k}: php {} / rust {}", e.to_string().chars().take(160).collect::<String>(), got.get(k).map(|g| g.to_string().chars().take(160).collect::<String>()).unwrap_or_default());
            }
        }
        for k in got.keys().filter(|k| !expected.contains_key(*k)) {
            diffs += 1;
            eprintln!("{name} stored {k}: only rust");
        }
        wire();
    }
    eprintln!("ok {ok}, diffs {diffs}");
    assert_eq!(diffs, 0);
}

// ---- the methods of tools/fake-servers/memcached-more.php ----

use php_memcached::FetchItem;

/// a typed literal of the fixture ({"s": hex}, {"i": n}, {"d": "1.5"}, {"b": bool})
fn literal(v: &Json) -> Stored {
    if let Some(d) = v.get("d") {
        return Stored::Double(d.as_str().unwrap().parse().unwrap());
    }
    stored(v, None)
}

fn enc_item(it: &FetchItem) -> Json {
    // PHP adds "cas" and "flags" only with a CAS token
    if it.cas != 0 {
        json!([it.key, enc_value(&it.value), true, it.flags])
    } else {
        json!([it.key, enc_value(&it.value), false, null])
    }
}

fn enc_fetched(items: &[FetchItem]) -> Json {
    let mut out: Vec<Json> = items.iter().map(enc_item).collect();
    out.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
    Json::Array(out)
}

/// pairs() of the PHP script: [key, value] sorted by key
fn sorted_pairs(mut pairs: Vec<(String, Json)>) -> Json {
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    json!({"a": pairs.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()})
}

fn raw(port: u16, data: &[u8]) -> String {
    use std::io::{BufRead, BufReader, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(data).unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    line.trim().to_string()
}

/// the pointer in libmemcached's messages differs between the runs
fn mask_pointer(msg: &str) -> String {
    match msg.strip_prefix("(0x") {
        Some(rest) => match rest.find(')') {
            Some(i) if rest[..i].bytes().all(|c| c.is_ascii_hexdigit()) => format!("(PTR){}", &rest[i + 1..]),
            _ => msg.to_string(),
        },
        None => msg.to_string(),
    }
}

/// one operation of memcached-more.php / memcached-io.php replayed with the port: the encoded return
/// value as the PHP script encodes it (stored_ports: the servers "stored" reads)
fn more_op(m: &mut Memcached, op: &Json, port: &dyn Fn(&str) -> u16, stored_ports: &[u16]) -> Json {
    let strings = |v: &Json| -> Vec<String> { v.as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect() };
    let ints = |v: &Json| -> Vec<i64> { v.as_array().unwrap().iter().map(|k| k.as_i64().unwrap()).collect() };
    let a = |i: usize| op[i].as_str().unwrap_or("");
    let b = |v: bool| json!({"b": v});
    match a(0) {
        "new" => {
            *m = Memcached::new(op[1].as_str());
            Json::Null
        }
        "addserver" => b(m.add_server("127.0.0.1", port(a(1)), 0)),
        "opt" => b(m.set_option(op[1].as_i64().unwrap(), opt_value(&op[2]))),
        "getopt" => match m.get_option(op[1].as_i64().unwrap()) {
            OptValue::Int(i) => json!({"i": i}),
            OptValue::Bool(v) => b(v),
            OptValue::Str(s) => enc_str(&s),
        },
        "flush" => b(m.flush(0)),
        "set" => {
            let v = literal(&op[2]);
            b(m.set_value(a(1), v.zval(), 0))
        }
        "get" => m.get(a(1)).map(|v| enc_value(&v)).unwrap_or(b(false)),
        "getext" => m.get_extended(a(1)).map(|e| enc_ext(&e)).unwrap_or(b(false)),
        "getmulti" => match m.get_multi(&strings(&op[1])) {
            Some(items) => sorted_pairs(items.into_iter().map(|(k, v)| (k, enc_value(&v))).collect()),
            None => b(false),
        },
        "getdelayed" => b(m.get_delayed(&strings(&op[1]), op[2].as_bool().unwrap())),
        "getdelayedbykey" => b(m.get_delayed_by_key(a(1), &strings(&op[2]), op[3].as_bool().unwrap())),
        "getdelayedcb" | "getdelayedbykeycb" => {
            let mut cb = vec![];
            let r = if a(0) == "getdelayedcb" {
                m.get_delayed_with(None, &strings(&op[1]), op[2].as_bool().unwrap(), |_, it| cb.push(it))
            } else {
                m.get_delayed_with(Some(a(1)), &strings(&op[2]), op[3].as_bool().unwrap(), |_, it| cb.push(it))
            };
            json!({"cb": enc_fetched(&cb), "ret": b(r)})
        }
        "fetch" => m.fetch().map(|it| json!({"item": enc_item(&it)})).unwrap_or(b(false)),
        "fetchloop" => {
            let mut got = vec![];
            while let Some(it) = m.fetch() {
                got.push(it);
            }
            json!({"items": enc_fetched(&got), "last": b(false)})
        }
        "fetchall" => m.fetch_all().map(|items| json!({"items": enc_fetched(&items)})).unwrap_or(b(false)),
        "getallkeys" => match m.get_all_keys() {
            Some(mut keys) => {
                keys.sort();
                json!({ "keys": keys })
            }
            None => b(false),
        },
        "append" => enc_opt_bool(m.append(a(1), a(2).as_bytes())),
        "incr" | "decr" => {
            let r = if a(0) == "incr" { m.increment(a(1), op[2].as_i64().unwrap(), op[3].as_i64(), 0) } else { m.decrement(a(1), op[2].as_i64().unwrap(), None, 0) };
            r.map(|v| json!({"i": v})).unwrap_or(b(false))
        }
        "touch" => b(m.touch(a(1), op[2].as_i64().unwrap())),
        "delete" => b(m.delete_time(a(1), op[2].as_i64().unwrap())),
        "deletemulti" => sorted_pairs(
            m.delete_multi(&strings(&op[1]))
                .into_iter()
                .map(|(k, r)| {
                    (
                        k,
                        match r {
                            DeleteResult::True => json!({"b": true}),
                            DeleteResult::Code(c) => json!({"i": c}),
                        },
                    )
                })
                .collect(),
        ),
        "setmulti" => {
            let lits: Vec<(String, Stored)> = op[1].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), literal(&p[1]))).collect();
            let items: Vec<(String, Zval)> = lits.iter().map(|(k, v)| (k.clone(), v.zval())).collect();
            b(m.set_multi_values(&items, 0))
        }
        "cas" => {
            let v = literal(&op[3]);
            b(m.cas(op[1].as_u64().unwrap(), a(2), v.zval(), 0))
        }
        "stats" => match m.get_stats(op[1].as_str()) {
            Some(s) => json!({"servers": s.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()}),
            None => b(false),
        },
        "version" => match m.get_version() {
            Some(v) => sorted_pairs(v.into_iter().map(|(k, v)| (k, enc_str(&v))).collect()),
            None => b(false),
        },
        "serverbykey" => match m.get_server_by_key(a(1)) {
            Some((host, port, weight)) => sorted_pairs(vec![("host".into(), enc_str(&host)), ("port".into(), json!({"i": port})), ("weight".into(), json!({"i": weight}))]),
            None => b(false),
        },
        "setencodingkey" => b(m.set_encoding_key(a(1).as_bytes())),
        "setbucket" => {
            let forward = if op[2].is_null() { None } else { Some(ints(&op[2])) };
            b(m.set_bucket(&ints(&op[1]), forward.as_deref(), op[3].as_i64().unwrap()))
        }
        "setsasl" => b(m.set_sasl_auth_data(a(1), a(2))),
        "ispersistent" => b(m.is_persistent()),
        "ispristine" => b(m.is_pristine()),
        "serverlist" => json!({"a": m.get_server_list().into_iter().map(|(h, p, _)| json!([h, p, null])).collect::<Vec<_>>()}),
        "lastdisconnected" => match m.get_last_disconnected_server() {
            Some((host, port)) => sorted_pairs(vec![("host".into(), enc_str(&host)), ("port".into(), json!({"i": port}))]),
            None => b(false),
        },
        "flushbuffers" => b(m.flush_buffers()),
        "quit" => b(m.quit()),
        "resetserverlist" => b(m.reset_server_list()),
        "raw" => enc_str(&raw(port(a(1)), &hex(a(2)))),
        "stored" => {
            let keys = strings(&op[1]);
            let mut out = vec![];
            for &port in stored_ports {
                let d = dump(port);
                for k in &keys {
                    if let Some(it) = d.get(k) {
                        out.push(json!([k, port, it[0], it[1]]));
                    }
                }
            }
            json!({ "a": out })
        }
        other => panic!("op {other}"),
    }
}

#[test]
#[ignore]
fn same_more_ops_as_php() {
    let path = std::env::var("MEMC_MORE").expect("MEMC_MORE");
    let fixture: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let p = ports(&fixture);
    let dead = fixture["dead"].as_u64().unwrap() as u16;
    let port = |name: &str| match name {
        "p1" => p[0],
        "p2" => p[1],
        "old" => p[2],
        "dead" => dead,
        other => panic!("port {other}"),
    };
    let (mut ok, mut diffs) = (0, 0);
    wire();
    for scenario in fixture["scenarios"].as_array().unwrap() {
        let name = scenario["name"].as_str().unwrap();
        let mut m = Memcached::new(None);
        for expected in scenario["ops"].as_array().unwrap() {
            let op = &expected["op"];
            let got = more_op(&mut m, op, &port, &[p[0], p[1]]);
            let got_wire = without_cas_tokens(wire().unwrap_or(Json::Null));
            let checks = [
                ("ret", expected["ret"].clone(), got),
                ("code", expected["code"].clone(), json!(m.get_result_code())),
                ("msg", expected["msg"].clone(), json!(m.get_result_message())),
                ("lastcode", expected["lastcode"].clone(), json!(m.get_last_error_code())),
                ("lastmsg", expected["lastmsg"].clone(), json!(mask_pointer(&m.get_last_error_message()))),
                ("errno", expected["errno"].clone(), json!(m.get_last_error_errno())),
                ("wire", without_cas_tokens(expected["wire"].clone()), got_wire),
            ];
            for (what, e, g) in checks {
                if e == g || (what == "wire" && e.is_null()) {
                    ok += 1;
                } else {
                    diffs += 1;
                    let s = |v: &Json| v.to_string().chars().take(300).collect::<String>();
                    eprintln!("{name} {} {what}: php {} / rust {}", s(op), s(&e), s(&g));
                }
            }
        }
        drop(m);
        wire();
    }
    eprintln!("ok {ok}, diffs {diffs}");
    assert_eq!(diffs, 0);
}

/// memcached-io.php: OPT_BUFFER_WRITES, OPT_NOREPLY, the order of fetch() with servers that answer
/// late, a partially fetched getDelayed(), persistent instances that share their connections and
/// OPT_NO_BLOCK; the wire includes every new connection
#[test]
#[ignore]
fn same_io_as_php() {
    let path = std::env::var("MEMC_IO").expect("MEMC_IO");
    let fixture: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let p = ports(&fixture);
    let port = |name: &str| match name {
        "p1" => p[0],
        "p2" => p[1],
        "p3" => p[2],
        other => panic!("port {other}"),
    };
    let strings = |v: &Json| -> Vec<String> { v.as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect() };
    let (mut ok, mut diffs) = (0, 0);
    wire();
    for scenario in fixture["scenarios"].as_array().unwrap() {
        let name = scenario["name"].as_str().unwrap();
        // the instances by handle in the order of their creation (PHP destroys them in that order)
        let mut objs: Vec<(String, Memcached)> = vec![];
        let mut cur: Option<String> = None;
        for expected in scenario["ops"].as_array().unwrap() {
            let op = &expected["op"];
            let a = |i: usize| op[i].as_str().unwrap_or("");
            let b = |v: bool| json!({"b": v});
            let got = match a(0) {
                "new" => {
                    let m = Memcached::new(op[2].as_str());
                    match objs.iter_mut().find(|(h, _)| h == a(1)) {
                        Some(slot) => slot.1 = m,
                        None => objs.push((a(1).to_string(), m)),
                    }
                    cur = Some(a(1).to_string());
                    Json::Null
                }
                "use" => {
                    cur = Some(a(1).to_string());
                    Json::Null
                }
                "drop" => {
                    if cur.as_deref() == Some(a(1)) {
                        cur = None;
                    }
                    objs.retain(|(h, _)| h != a(1));
                    Json::Null
                }
                "delay" => enc_str(&raw(port(a(1)), format!("fake_delay {}\r\n", op[2]).as_bytes())),
                _ => {
                    let m = &mut objs.iter_mut().find(|(h, _)| Some(h) == cur.as_ref()).unwrap().1;
                    match a(0) {
                        "add" => b(m.add(a(1), literal(&op[2]).zval(), 0)),
                        "replace" => b(m.replace(a(1), literal(&op[2]).zval(), 0)),
                        "prepend" => enc_opt_bool(m.prepend(a(1), a(2).as_bytes())),
                        "getmultiseq" => match m.get_multi(&strings(&op[1])) {
                            Some(items) => json!({"a": items.into_iter().map(|(k, v)| json!([k, enc_value(&v)])).collect::<Vec<_>>()}),
                            None => b(false),
                        },
                        "fetchseq" => {
                            let mut got = vec![];
                            while let Some(it) = m.fetch() {
                                got.push(enc_item(&it));
                            }
                            json!({"items": got, "last": b(false)})
                        }
                        "fetchallseq" => m.fetch_all().map(|items| json!({"items": items.iter().map(enc_item).collect::<Vec<_>>()})).unwrap_or(b(false)),
                        _ => more_op(m, op, &port, &p),
                    }
                }
            };
            let got_wire = without_cas_tokens(wire().unwrap_or(Json::Null));
            let state = match objs.iter().find(|(h, _)| Some(h) == cur.as_ref()) {
                Some((_, m)) => [
                    json!(m.get_result_code()),
                    json!(m.get_result_message()),
                    json!(m.get_last_error_code()),
                    json!(mask_pointer(&m.get_last_error_message())),
                    json!(m.get_last_error_errno()),
                ],
                None => [Json::Null, Json::Null, Json::Null, Json::Null, Json::Null],
            };
            let [code, msg, lastcode, lastmsg, errno] = state;
            let checks = [
                ("ret", expected["ret"].clone(), got),
                ("code", expected["code"].clone(), code),
                ("msg", expected["msg"].clone(), msg),
                ("lastcode", expected["lastcode"].clone(), lastcode),
                ("lastmsg", expected["lastmsg"].clone(), lastmsg),
                ("errno", expected["errno"].clone(), errno),
                ("wire", without_cas_tokens(expected["wire"].clone()), got_wire),
            ];
            for (what, e, g) in checks {
                if e == g || (what == "wire" && e.is_null()) {
                    ok += 1;
                } else {
                    diffs += 1;
                    let s = |v: &Json| v.to_string().chars().take(400).collect::<String>();
                    eprintln!("{name} {} {what}: php {} / rust {}", s(op), s(&e), s(&g));
                }
            }
        }
        drop(objs);
        for name in ["p1", "p2", "p3"] {
            raw(port(name), b"fake_delay 0\r\n");
        }
        wire();
    }
    eprintln!("ok {ok}, diffs {diffs}");
    assert_eq!(diffs, 0);
}
