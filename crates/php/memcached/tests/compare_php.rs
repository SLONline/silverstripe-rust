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
    let (mut ok, mut diffs) = (0, 0);
    for config in fixture["configs"].as_array().unwrap() {
        let name = config["name"].as_str().unwrap();
        let mut m = Memcached::new(None);
        m.add_server("127.0.0.1", 21211, 0);
        m.add_server("127.0.0.1", 21212, 0);
        for o in config["options"].as_array().unwrap() {
            m.set_option(o[0].as_i64().unwrap(), opt_value(&o[1]));
        }
        m.flush(0);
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
        }
        // what was stored: server, flags, payload, whether it expires
        let mut got = serde_json::Map::new();
        for port in [21211u16, 21212] {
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
    }
    eprintln!("ok {ok}, diffs {diffs}");
    assert_eq!(diffs, 0);
}
