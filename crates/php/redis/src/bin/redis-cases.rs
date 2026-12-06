//! The Rust side of tools/redis-compare.sh: runs the method calls of a case file through
//! [`php_redis::Redis::call_method`] against tools/fake-servers/redis.py and prints one line per call
//! in the format of tools/redis-php.php (see there for the case file format).
//! Usage: redis-cases PORT CASEFILE

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;

use php_redis::serial::json_decode;
use php_redis::zval::Zval;
use php_redis::{Object, Redis};

fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let c = b[i + 1];
            match c {
                b'r' => out.push(b'\r'),
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'x' if i + 3 < b.len() + 0 && b[i + 2..i + 4].iter().all(|c| c.is_ascii_hexdigit()) => {
                    out.push(u8::from_str_radix(std::str::from_utf8(&b[i + 2..i + 4]).unwrap(), 16).unwrap());
                    i += 4;
                    continue;
                }
                c => out.push(c),
            }
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

struct Control(BufReader<TcpStream>);

impl Control {
    fn send(&mut self, args: &[&[u8]]) {
        let mut cmd = format!("*{}\r\n", args.len()).into_bytes();
        for a in args {
            cmd.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
            cmd.extend_from_slice(a);
            cmd.extend_from_slice(b"\r\n");
        }
        self.0.get_mut().write_all(&cmd).unwrap();
        let mut line = vec![];
        self.0.read_until(b'\n', &mut line).unwrap();
    }
}

fn connect(port: &str) -> Object {
    let mut r = Redis::new();
    let mut args = vec![Zval::str("127.0.0.1"), Zval::Long(port.parse().unwrap()), Zval::Long(0), Zval::Null, Zval::Long(0), Zval::Double(0.3)];
    if let Err(e) = r.call_method("connect", &mut args) {
        eprintln!("connect: {}", e.message);
    }
    Object::Redis(Box::new(r))
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let (port, file) = (&argv[1], &argv[2]);
    let mut control = Control(BufReader::new(TcpStream::connect(format!("127.0.0.1:{port}")).unwrap()));
    control.send(&[b"FAKE.RESET"]);
    let mut redis = connect(port);
    let mut last_error = Zval::Null;
    let mut fresh = false;
    let mut timing = false;
    let mut instances: std::collections::HashMap<String, Object> = std::collections::HashMap::new();
    let mut current = "default".to_string();
    let port2 = (port.parse::<u16>().unwrap() + 100).to_string();
    let port3 = (port.parse::<u16>().unwrap() + 200).to_string();
    let by_ref = |m: &str| match m {
        "scan" => Some(0),
        "hscan" | "sscan" | "zscan" => Some(1),
        _ => None,
    };
    let text = std::fs::read(file).unwrap();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for (i, raw) in text.split(|c| *c == b'\n').enumerate() {
        let line = String::from_utf8_lossy(raw);
        let line = line.trim();
        let no = i + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        control.send(&[b"FAKE.CASE", no.to_string().as_bytes()]);
        if let Some(r) = line.strip_prefix("@reply ") {
            control.send(&[b"FAKE.NEXT", &unescape(r)]);
            continue;
        }
        if let Some(t) = line.strip_prefix("@bulk ") {
            let t = unescape(t);
            let mut b = format!("${}\r\n", t.len()).into_bytes();
            b.extend_from_slice(&t);
            b.extend_from_slice(b"\r\n");
            control.send(&[b"FAKE.NEXT", &b]);
            continue;
        }
        if let Some(r) = line.strip_prefix("@ini ") {
            let (name, value) = r.split_once(' ').unwrap_or((r, ""));
            php_redis::pool::ini_set(name, value);
            continue;
        }
        if let Some(r) = line.strip_prefix("@fake ") {
            let r = r.replace("$PORT3", &port3).replace("$PORT2", &port2).replace("$PORT", port);
            let args: Vec<&[u8]> = r.split(' ').map(|a| a.as_bytes()).collect();
            control.send(&args);
            continue;
        }
        if let Some(ms) = line.strip_prefix("@sleep ") {
            std::thread::sleep(std::time::Duration::from_millis(ms.parse().unwrap_or(0)));
            continue;
        }
        if line == "@timing" {
            timing = true;
            continue;
        }
        if let Some(name) = line.strip_prefix("@use ") {
            let next = instances.remove(name).unwrap_or_else(|| Object::Redis(Box::default()));
            instances.insert(std::mem::replace(&mut current, name.to_string()), std::mem::replace(&mut redis, next));
            last_error = Zval::Null;
            writeln!(out, "{no} @use").unwrap();
            continue;
        }
        if line == "@free" {
            redis = Object::Redis(Box::default());
            last_error = Zval::Null;
            writeln!(out, "{no} @free").unwrap();
            continue;
        }
        if line == "@fresh" {
            fresh = true;
            continue;
        }
        if line == "@reconnect" {
            redis = connect(port);
            last_error = Zval::Null;
            continue;
        }
        if let Some(r) = line.strip_prefix("@new ") {
            let r = r.replace("$PORT3", &port3).replace("$PORT2", &port2).replace("$PORT", port);
            let (class, json) = r.split_once(' ').unwrap_or((&r, "[]"));
            let args: Vec<Zval> = match json_decode(json.as_bytes()) {
                Some(Zval::Arr(a)) => a.into_values().collect(),
                _ => vec![],
            };
            let mut res = String::new();
            match Object::construct(class, &args) {
                Ok((o, warnings)) => {
                    redis = o;
                    for w in warnings {
                        res.push_str(&format!(" warning={}", Zval::str(w.as_bytes()).dump()));
                    }
                }
                Err(e) => {
                    redis = Object::Redis(Box::default());
                    res = format!(" EXC({}): {}", e.class, e.message);
                }
            }
            last_error = Zval::Null;
            writeln!(out, "{no} @new{res}").unwrap();
            continue;
        }
        if line == "@new" {
            redis = Object::Redis(Box::default());
            last_error = Zval::Null;
            writeln!(out, "{no} @new").unwrap();
            continue;
        }
        let line = line.replace("$PORT3", &port3).replace("$PORT2", &port2).replace("$PORT", port);
        let (method, json) = line.split_once(' ').unwrap_or((&line, "[]"));
        let mut args: Vec<Zval> = match json_decode(json.as_bytes()) {
            Some(Zval::Arr(a)) => a.into_values().collect(),
            _ => {
                writeln!(out, "{no} {method} BAD ARGS").unwrap();
                continue;
            }
        };
        if fresh {
            redis = connect(port);
            last_error = Zval::Null;
        }
        let passed = args.len();
        let t0 = std::time::Instant::now();
        let mut res = match redis.call_method(method, &mut args) {
            Ok(v) => v.dump(),
            Err(e) => format!("EXC({}): {}", e.class, e.message),
        };
        if timing {
            res.push_str(&format!(" t={}", t0.elapsed().as_millis() / 100));
        }
        if let Some(i) = by_ref(&method.to_ascii_lowercase())
            && i < passed
        {
            res.push_str(&format!(" ref={}", args[i].dump()));
        }
        let warnings = redis.take_warnings();
        let err = redis.call_method("getLastError", &mut vec![]).unwrap_or(Zval::Null);
        if err != last_error {
            res.push_str(&format!(" err={}", err.dump()));
            last_error = err;
        }
        for w in warnings {
            res.push_str(&format!(" warning={}", Zval::str(w.as_bytes()).dump()));
        }
        control.send(&[b"FAKE.CLEAR"]);
        writeln!(out, "{no} {method} => {res}").unwrap();
    }
}
