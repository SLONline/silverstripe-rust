//! The methods of `\Redis` (phpredis 6.1.0) over PHP values: [`Redis::call_method`] takes the method
//! name and its arguments as PHP passes them, coerces them to the declared parameter types (the
//! signatures of src/signatures.txt, taken from ReflectionClass('Redis')), builds the command as
//! phpredis' redis_commands.c does (key prefix, serializer, argument formats) and turns the reply into
//! the PHP value through the reply callbacks of library.c. In MULTI and PIPELINE mode the callbacks are
//! queued and exec() applies them.

use std::sync::OnceLock;

use crate::redis::*;
use crate::zval::{atof, atol, fmt_g17, numeric_string, Key, Number, PhpArray, Zval};

/// a parameter of a method's signature
#[derive(Clone, Debug)]
pub(crate) struct Param {
    ty: String,
    name: String,
    by_ref: bool,
    variadic: bool,
    default: Option<Zval>,
}

#[derive(Clone, Debug)]
pub(crate) struct Sig {
    pub(crate) name: String,
    params: Vec<Param>,
}

fn json_default(s: &str) -> Zval {
    crate::serial::json_decode(s.as_bytes()).unwrap_or(Zval::Null)
}

/// the method signatures of a class (ReflectionClass of phpredis 6.1: signatures*.txt)
fn signatures_of(class: &str) -> &'static Vec<Sig> {
    static REDIS: OnceLock<Vec<Sig>> = OnceLock::new();
    static SENTINEL: OnceLock<Vec<Sig>> = OnceLock::new();
    static ARRAY: OnceLock<Vec<Sig>> = OnceLock::new();
    static CLUSTER: OnceLock<Vec<Sig>> = OnceLock::new();
    match class {
        "RedisSentinel" => SENTINEL.get_or_init(|| parse_signatures(include_str!("signatures-sentinel.txt"))),
        "RedisArray" => ARRAY.get_or_init(|| parse_signatures(include_str!("signatures-array.txt"))),
        "RedisCluster" => CLUSTER.get_or_init(|| parse_signatures(include_str!("signatures-cluster.txt"))),
        _ => REDIS.get_or_init(|| parse_signatures(include_str!("signatures.txt"))),
    }
}

fn parse_signatures(text: &str) -> Vec<Sig> {
    {
        text.lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let (name, rest) = l.split_once('(').unwrap();
                let rest = rest.strip_suffix(')').unwrap();
                let params = if rest.is_empty() {
                    vec![]
                } else {
                    rest.split(", ")
                        .map(|p| {
                            let (ty, rest) = p.split_once(' ').unwrap();
                            let (decl, default) = match rest.split_once('=') {
                                Some((d, v)) => (d, Some(json_default(v))),
                                None => (rest, None),
                            };
                            let by_ref = decl.starts_with('&');
                            let decl = decl.trim_start_matches('&');
                            let variadic = decl.starts_with("...");
                            Param { ty: ty.to_string(), name: decl.trim_start_matches("...").trim_start_matches('$').to_string(), by_ref, variadic, default }
                        })
                        .collect()
                };
                Sig { name: name.to_string(), params }
            })
            .collect()
    }
}

fn type_error(method: &str, i: usize, p: &Param, v: &Zval) -> Exception {
    Exception { class: "TypeError", message: format!("{method}(): Argument #{} (${}) must be of type {}, {} given", i + 1, p.name, p.ty, v.type_name()) }
}

/// the arguments of `$object->$name(...$args)` checked against the signature of the method of
/// `class` (ArgumentCountError, TypeError, coercion, defaults): the method's declared name and the
/// arguments; an unknown method is an Error
pub(crate) fn check_args(class: &str, name: &str, args: &[Zval]) -> Res<(Sig, Args)> {
    let sig = signatures_of(class).iter().find(|s| s.name.eq_ignore_ascii_case(name)).ok_or_else(|| Exception { class: "Error", message: format!("Call to undefined method {class}::{name}()") })?.clone();
    let required = sig.params.iter().filter(|p| p.default.is_none() && !p.variadic).count();
    let max = if sig.params.last().is_some_and(|p| p.variadic) { usize::MAX } else { sig.params.len() };
    if args.len() < required || args.len() > max {
        let what = if max == usize::MAX || args.len() < required && required != max { "at least" } else if required == max { "exactly" } else { "at most" };
        let n = if args.len() < required { required } else { max };
        return Err(Exception { class: "ArgumentCountError", message: format!("{class}::{}() expects {what} {n} argument{}, {} given", sig.name, if n == 1 { "" } else { "s" }, args.len()) });
    }
    let argc = args.len();
    let full = format!("{class}::{}", sig.name);
    let mut coerced = vec![];
    for (i, v) in args.iter().enumerate() {
        let p = &sig.params[i.min(sig.params.len() - 1)];
        coerced.push(coerce(&full, i, p, v.clone())?);
    }
    for p in sig.params.iter().skip(argc) {
        if p.variadic {
            break;
        }
        coerced.push(p.default.clone().unwrap_or(Zval::Null));
    }
    Ok((sig, Args { v: coerced, argc }))
}

/// the by-reference arguments (the SCAN iterators) back into the caller's arguments
pub(crate) fn write_back(sig: &Sig, a: &Args, args: &mut [Zval]) {
    for (i, p) in sig.params.iter().enumerate() {
        if p.by_ref && i < args.len() {
            args[i] = a.v[i].clone();
        }
    }
}

/// the parameter coercion of PHP's internal functions in coercive typing mode
fn coerce(method: &str, i: usize, p: &Param, v: Zval) -> Res<Zval> {
    let nullable = p.ty.starts_with('?') || p.ty.split('|').any(|t| t == "null") || p.ty == "mixed";
    let types: Vec<&str> = p.ty.trim_start_matches('?').split('|').collect();
    let has = |t: &str| types.contains(&t);
    if has("mixed") {
        return Ok(v);
    }
    match &v {
        Zval::Null if nullable => return Ok(v),
        Zval::Arr(_) if has("array") => return Ok(v),
        Zval::Arr(_) | Zval::Object(_) => return Err(type_error(method, i, p, &v)),
        Zval::Str(_) if has("string") => return Ok(v),
        Zval::Long(_) if has("int") => return Ok(v),
        Zval::Double(_) if has("float") => return Ok(v),
        Zval::Bool(_) if has("bool") => return Ok(v),
        _ => {}
    }
    // phpredis parses a union typed parameter as a plain zval (Z_PARAM_ZVAL): scalars stay as given
    if types.len() > 1 && !matches!(v, Zval::Arr(_) | Zval::Object(_)) {
        return Ok(v);
    }
    // scalar conversions in the order PHP tries them: int, float, string, bool
    let v = if matches!(v, Zval::Null) { Zval::Null } else { v };
    if has("int") {
        match &v {
            Zval::Double(f) if f.is_finite() && (!has("float")) => return Ok(Zval::Long(*f as i64)),
            Zval::Bool(b) => return Ok(Zval::Long(*b as i64)),
            Zval::Null => return Ok(Zval::Long(0)),
            Zval::Str(s) => match numeric_string(s) {
                Some(Number::Long(l)) => return Ok(Zval::Long(l)),
                Some(Number::Double(f)) if has("float") => return Ok(Zval::Double(f)),
                Some(Number::Double(f)) if f.is_finite() && !has("string") => return Ok(Zval::Long(f as i64)),
                _ if !has("float") && !has("string") && !has("bool") => return Err(type_error(method, i, p, &v)),
                _ => {}
            },
            _ => {}
        }
    }
    if has("float") {
        match &v {
            Zval::Long(l) => return Ok(Zval::Double(*l as f64)),
            Zval::Bool(b) => return Ok(Zval::Double(*b as i64 as f64)),
            Zval::Null => return Ok(Zval::Double(0.0)),
            Zval::Str(s) => match numeric_string(s) {
                Some(Number::Long(l)) => return Ok(Zval::Double(l as f64)),
                Some(Number::Double(f)) => return Ok(Zval::Double(f)),
                None if !has("string") && !has("bool") => return Err(type_error(method, i, p, &v)),
                None => {}
            },
            _ => {}
        }
    }
    if has("string") {
        return Ok(Zval::Str(v.to_bytes()));
    }
    if has("bool") {
        return Ok(Zval::Bool(v.truthy()));
    }
    if has("array") && matches!(v, Zval::Null) {
        return Err(type_error(method, i, p, &v));
    }
    Err(type_error(method, i, p, &v))
}

/// the reply decoders of single methods (in MULTI and PIPELINE mode they are queued)
#[derive(Clone, Debug)]
pub(crate) enum Custom {
    /// zMscore: the doubles of a multi-bulk
    Doubles,
    /// command(): an array reply recursively, anything else false
    VariantArray,
    /// lmpop / blmpop (false) and zmpop / bzmpop (true): [key, [items]]
    Mpop(bool),
    /// (p|s)unsubscribe outside a subscription: channel => success
    Unsubscribe(usize),
    /// GEOSEARCH with WITHDIST / WITHCOORD / WITHHASH
    GeoSearch,
    /// XRANGE / XREVRANGE / XCLAIM: id => [field => value]
    Stream,
    /// XREAD / XREADGROUP: stream => [id => [field => value]]
    StreamRead,
    /// XCLAIM (JUSTID: ids)
    XClaim,
    /// XAUTOCLAIM: [next id, messages, deleted ids]
    XAutoClaim,
    /// XINFO
    XInfo,
    /// ACL GETUSER and ACL LOG
    AclGetuser,
    AclLog,
    /// FUNCTION LIST / STATS
    Function,
    /// RESET
    Reset,
    /// PING: a variant reply whose status is true even with OPT_REPLY_LITERAL
    Ping,
    /// sentinel_mbulk_reply_zipped_assoc: a multi-bulk of zipped multi-bulks (an error reply is kept
    /// as the last error, without an exception)
    SentinelAssoc,
}

impl Redis {
    /// $redis->$name(...$args): the PHP return value or the exception it throws; by-reference
    /// arguments (the SCAN iterators) are updated in `args`; warnings are in `self.warnings`
    pub fn call_method(&mut self, name: &str, args: &mut Vec<Zval>) -> Res<Zval> {
        self.warnings.clear();
        let (sig, mut a) = check_args("Redis", name, args)?;
        let out = self.dispatch(&sig.name, &mut a);
        write_back(&sig, &a, args);
        out
    }

    /// subscribe() / psubscribe() / ssubscribe() with a Rust callback: `kind` is the command
    /// (SUBSCRIBE, PSUBSCRIBE or SSUBSCRIBE); the callback gets `($redis, [pattern,] channel, message)`
    /// as its arguments ([pattern, channel, message] for PSUBSCRIBE, [channel, message] otherwise) and
    /// ends the loop by returning false; the loop also ends when the server confirms that no
    /// subscription is left. Not compared with phpredis (its callback is a PHP callable).
    pub fn subscribe_with(&mut self, kind: &str, channels: &[Vec<u8>], mut callback: impl FnMut(&mut Redis, Vec<Zval>) -> bool) -> Res<Zval> {
        if channels.is_empty() || self.mode != ATOMIC {
            return Ok(Zval::Bool(false));
        }
        let mut c = vec![kind.to_ascii_uppercase().into_bytes()];
        for ch in channels {
            c.push(self.key(ch));
        }
        self.ensure_connected()?;
        self.send(&command(&c))?;
        let confirm = kind.to_ascii_lowercase().into_bytes();
        for _ in channels {
            let Some(n) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
            let items = self.mbulk_items(n, false)?;
            if !matches!(items.first(), Some(Zval::Str(t)) if *t == confirm) {
                return Ok(Zval::Bool(false));
            }
        }
        loop {
            let Some(n) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
            let items = self.mbulk_items(n, false)?;
            let typ = items.first().map(|t| t.to_bytes()).unwrap_or_default();
            let args = match typ.as_slice() {
                b"message" | b"smessage" if items.len() == 3 => {
                    let msg = match &items[2] {
                        Zval::Str(b) => self.unpack(b),
                        v => v.clone(),
                    };
                    vec![items[1].clone(), msg]
                }
                b"pmessage" if items.len() == 4 => {
                    let msg = match &items[3] {
                        Zval::Str(b) => self.unpack(b),
                        v => v.clone(),
                    };
                    vec![items[1].clone(), items[2].clone(), msg]
                }
                b"unsubscribe" | b"punsubscribe" | b"sunsubscribe" => {
                    if matches!(items.get(2), Some(Zval::Str(c)) if c.as_slice() == b":0") {
                        return Ok(Zval::Bool(true));
                    }
                    continue;
                }
                _ => continue,
            };
            if !callback(self, args) {
                return Ok(Zval::Bool(true));
            }
        }
    }

    /// zval_get_string() with its "Array to string conversion" warning
    pub(crate) fn zstr(&mut self, v: &Zval) -> Vec<u8> {
        if matches!(v, Zval::Arr(_)) {
            self.warnings.push("Array to string conversion".into());
        }
        v.to_bytes()
    }

    fn zkey(&mut self, v: &Zval) -> Vec<u8> {
        let s = self.zstr(v);
        self.key(&s)
    }

    fn warn(&mut self, m: impl Into<String>) {
        self.warnings.push(m.into());
    }

    // ---- sending ----

    /// a command with its reply callback: in ATOMIC mode the PHP value, in MULTI / PIPELINE mode $this
    pub(crate) fn run(&mut self, args: Vec<Vec<u8>>, h: H) -> Res<Zval> {
        let bytes = command(&args);
        if self.mode & PIPELINE != 0 {
            self.pipeline_buf.extend_from_slice(&bytes);
            match &mut self.pipeline_multi {
                Some(m) => {
                    m.push(h);
                    self.callbacks.push(H::Queued);
                }
                None => self.callbacks.push(h),
            }
            return Ok(Zval::Object("Redis".into()));
        }
        self.ensure_connected()?;
        self.send(&bytes)?;
        if self.mode & MULTI != 0 {
            let ok = matches!(self.sock_read()?, Some(r) if r.starts_with(b"+QUEUED"));
            if !ok {
                return Ok(Zval::Bool(false));
            }
            self.callbacks.push(h);
            return Ok(Zval::Object("Redis".into()));
        }
        self.apply(&h)
    }

    /// a reply callback on the next reply
    pub(crate) fn apply(&mut self, h: &H) -> Res<Zval> {
        Ok(match h {
            H::Bool | H::MultiStart => Zval::Bool(matches!(self.sock_read()?, Some(r) if r.first() == Some(&b'+'))),
            H::Watch(on) => {
                // redis_watch_response / redis_unwatch_response: the success callback sets watching
                let ok = matches!(self.sock_read()?, Some(r) if r.first() == Some(&b'+'));
                if ok {
                    self.watching = *on;
                }
                Zval::Bool(ok)
            }
            H::Select(db) => {
                let ok = matches!(self.sock_read()?, Some(r) if r.first() == Some(&b'+'));
                if ok {
                    self.dbnum = *db;
                }
                Zval::Bool(ok)
            }
            H::Auth(creds) => {
                let ok = matches!(self.sock_read()?, Some(r) if r.first() == Some(&b'+'));
                if ok {
                    self.auth = Some(creds.clone());
                }
                Zval::Bool(ok)
            }
            H::One => Zval::Bool(matches!(self.sock_read()?, Some(r) if r.starts_with(b":1"))),
            H::Long => match self.sock_read()? {
                Some(r) if r.first() == Some(&b':') => Zval::Long(atol(&r[1..])),
                _ => Zval::Bool(false),
            },
            H::Str(unpack) => match self.sock_read()? {
                Some(r) if *unpack => self.unpack(&r),
                Some(r) => Zval::Str(r),
                None => Zval::Bool(false),
            },
            H::Double => match self.sock_read()? {
                Some(r) => Zval::Double(atof(&r)),
                None => Zval::Bool(false),
            },
            H::Type => match self.sock_read()? {
                Some(r) => Zval::Long(match r.as_slice() {
                    b"+string" => 1,
                    b"+set" => 2,
                    b"+list" => 3,
                    b"+zset" => 4,
                    b"+hash" => 5,
                    b"+stream" => 6,
                    _ => 0,
                }),
                None => Zval::Bool(false),
            },
            H::Info => match self.sock_read()? {
                Some(r) => Zval::Arr(parse_info(&r)),
                None => Zval::Bool(false),
            },
            H::ClientList => match self.sock_read()? {
                Some(r) => {
                    let mut out = PhpArray::new();
                    for line in r.split(|c| *c == b'\n').filter(|l| !l.is_empty()) {
                        out.push(Zval::Arr(parse_client_line(line)));
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            H::ClientInfo => match self.sock_read()? {
                Some(r) => {
                    let line = r.split(|c| *c == b'\n').next().unwrap_or_default();
                    Zval::Arr(parse_client_line(line))
                }
                None => Zval::Bool(false),
            },
            H::Mbulk(unpack) => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => Zval::Arr(PhpArray::list(self.mbulk_items(n, *unpack)?)),
                None => Zval::Bool(false),
            },
            H::Zipped(key_unpack, decode) => match self.mbulk_header()? {
                // (OPT_NULL_MULTIBULK_AS_NULL does not apply)
                Some(n) if n < 0 => Zval::Arr(PhpArray::new()),
                Some(n) => {
                    let items = self.mbulk_items(n, false)?;
                    let mut out = PhpArray::new();
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        let k = if *key_unpack {
                            let kv = match &k {
                                Zval::Str(b) => self.unpack(b),
                                k => k.clone(),
                            };
                            self.zstr(&kv)
                        } else {
                            k.to_bytes()
                        };
                        let v = match (decode, &v) {
                            (Decode::Unpack, Zval::Str(b)) => self.unpack(b),
                            _ => decode_score(&v, *decode),
                        };
                        out.set(Key::from_bytes(&k), v);
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            H::Assoc(fields) => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => {
                    let mut out = PhpArray::new();
                    for i in 0..n.max(0) as usize {
                        let v = match self.sock_read()? {
                            Some(b) => self.unpack(&b),
                            None => Zval::Bool(false),
                        };
                        let k = fields.get(i).map(|f| f.to_bytes()).unwrap_or_default();
                        out.set(Key::from_bytes(&k), v);
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            H::Variant => {
                let lit = self.reply_literal;
                self.read_variant(lit)?
            }
            H::RawVariant => self.read_variant(true)?,
            H::Lpos(count) => {
                let (t, n) = self.read_reply_type()?;
                if !*count {
                    if (t == b':' || t == b'$') && n >= 0 {
                        Zval::Long(n)
                    } else {
                        if t == b'-' || t == b'+' {
                            self.gets()?;
                        }
                        Zval::Bool(false)
                    }
                } else if t == b'*' {
                    let mut out = PhpArray::new();
                    for _ in 0..n.max(0) {
                        let l = self.gets()?;
                        out.push(Zval::Long(atol(l.get(1..).unwrap_or_default())));
                    }
                    Zval::Arr(out)
                } else {
                    if t == b'-' || t == b'+' {
                        self.gets()?;
                    }
                    Zval::Bool(false)
                }
            }
            H::Queued => {
                self.sock_read()?;
                Zval::Null
            }
            H::PipelineExec(hs) => match self.mbulk_header()? {
                Some(n) if n >= 0 => {
                    let mut out = PhpArray::new();
                    for h in hs {
                        out.push(self.apply(h)?);
                    }
                    Zval::Arr(out)
                }
                _ => Zval::Bool(false),
            },
            H::Custom(c) => self.apply_custom(c)?,
        })
    }

    fn apply_custom(&mut self, c: &Custom) -> Res<Zval> {
        Ok(match c {
            Custom::Doubles => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => {
                    let mut out = PhpArray::new();
                    for _ in 0..n {
                        out.push(match self.sock_read()? {
                            Some(b) => Zval::Double(atof(&b)),
                            None => Zval::Bool(false),
                        });
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            Custom::VariantArray => {
                let line = self.gets()?;
                if line.first() == Some(&b'*') {
                    let lit = self.reply_literal;
                    self.variant_of(&line, lit, true)?
                } else {
                    if line.first() == Some(&b'-') {
                        self.set_err(&line[1..]);
                        self.error_throw()?;
                    } else if line.first() == Some(&b'$') {
                        self.read_bulk(atol(&line[1..]))?;
                    }
                    Zval::Bool(false)
                }
            }
            Custom::Mpop(zset) => self.mpop_reply(*zset)?,
            Custom::Unsubscribe(n) => {
                let mut out = PhpArray::new();
                for _ in 0..*n {
                    let line = self.gets()?;
                    if line.first() != Some(&b'*') {
                        if line.first() == Some(&b'-') {
                            self.set_err(&line[1..]);
                        }
                        return Ok(Zval::Bool(false));
                    }
                    let n = atol(&line[1..]);
                    if n < 0 {
                        return Ok(Zval::Bool(false));
                    }
                    let items = self.mbulk_items(n, false)?;
                    let Some(chan) = items.get(1) else { return Ok(Zval::Bool(false)) };
                    let ok = matches!(items.get(2), Some(Zval::Str(c)) if c.first() == Some(&b':'));
                    out.set(Key::from_bytes(&chan.to_bytes()), Zval::Bool(ok));
                }
                Zval::Arr(out)
            }
            Custom::Ping => self.read_variant(false)?,
            Custom::SentinelAssoc => {
                let line = self.gets()?;
                if line.first() != Some(&b'*') {
                    if line.first() == Some(&b'-') {
                        self.set_err(&line[1..]);
                    }
                    return Ok(Zval::Bool(false));
                }
                let mut out = PhpArray::new();
                for _ in 0..atol(&line[1..]).max(0) {
                    out.push(self.apply(&H::Zipped(false, Decode::None))?);
                }
                Zval::Arr(out)
            }
            Custom::Reset => {
                let r = self.sock_read()?;
                let ok = matches!(r, Some(ref r) if r.as_slice() == b"+RESET");
                if ok {
                    // PHP_METHOD(Redis, reset): AUTH is sent again before the next command
                    self.dbnum = 0;
                    self.status = Status::Connected;
                    self.watching = false;
                }
                Zval::Bool(ok)
            }
            Custom::GeoSearch => {
                // GEOSEARCH with WITH* options: only an array reply is read
                let line = self.gets()?;
                if line.first() != Some(&b'*') {
                    if line.first() == Some(&b'-') {
                        self.set_err(&line[1..]);
                        self.error_throw()?;
                    } else if line.first() == Some(&b'$') {
                        self.read_bulk(atol(&line[1..]))?;
                    }
                    return Ok(Zval::Bool(false));
                }
                let lit = self.reply_literal;
                match self.variant_of(&line, lit, true)? {
                    Zval::Arr(a) => Zval::Arr(geo_convert(a)),
                    v => v,
                }
            }
            Custom::Stream => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => match self.stream_messages(n)? {
                    Some(a) => Zval::Arr(a),
                    None => Zval::Bool(false),
                },
                None => Zval::Bool(false),
            },
            Custom::StreamRead => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => {
                    let mut out = PhpArray::new();
                    for _ in 0..n {
                        let Some(2) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
                        let Some(name) = self.sock_read()? else { return Ok(Zval::Bool(false)) };
                        let Some(m) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
                        let Some(msgs) = self.stream_messages(m)? else { return Ok(Zval::Bool(false)) };
                        out.set_str(&name, Zval::Arr(msgs));
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            Custom::XClaim => match self.mbulk_header()? {
                Some(n) if n < 0 => self.nil_mbulk(),
                Some(n) => match self.xclaim_items(n)? {
                    Some(a) => Zval::Arr(a),
                    None => Zval::Bool(false),
                },
                None => Zval::Bool(false),
            },
            Custom::XAutoClaim => match self.mbulk_header()? {
                // the next id is read whatever the array's length (an empty array waits for it)
                Some(n) => {
                    let mut out = PhpArray::new();
                    let (t, len) = self.read_reply_type()?;
                    if t != b'$' {
                        return Ok(Zval::Bool(false));
                    }
                    let Some(next) = self.read_bulk(len)? else { return Ok(Zval::Bool(false)) };
                    out.push(Zval::Str(next));
                    let Some(m) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
                    let Some(claimed) = self.xclaim_items(m)? else { return Ok(Zval::Bool(false)) };
                    out.push(Zval::Arr(claimed));
                    if n > 2 {
                        let Some(d) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
                        let ids = self.mbulk_items(d, false)?;
                        out.push(Zval::Arr(PhpArray::list(ids)));
                    }
                    Zval::Arr(out)
                }
                None => Zval::Bool(false),
            },
            Custom::XInfo => match self.mbulk_header()? {
                Some(n) => {
                    let mut out = PhpArray::new();
                    if self.xinfo_read(n, &mut out)? { Zval::Arr(out) } else { Zval::Bool(false) }
                }
                None => Zval::Bool(false),
            },
            Custom::Function => {
                let lit = self.reply_literal;
                let line = self.gets()?;
                if line.first() != Some(&b'*') {
                    if line.first() == Some(&b'-') {
                        self.set_err(&line[1..]);
                        self.error_throw()?;
                    } else if line.first() == Some(&b'$') {
                        self.read_bulk(atol(&line[1..]))?;
                    }
                    return Ok(Zval::Bool(false));
                }
                match self.variant_of(&line, lit, true)? {
                    Zval::Arr(a) => map_convert(a),
                    v => v,
                }
            }
            Custom::AclGetuser | Custom::AclLog => {
                // redis_acl_custom_reply(): no error is recorded for a non-array reply
                let line = self.gets()?;
                if line.first() != Some(&b'*') {
                    return Ok(Zval::Bool(false));
                }
                let n = atol(&line[1..]);
                let mut out = PhpArray::new();
                let ok = if matches!(c, Custom::AclGetuser) { self.acl_getuser(n, &mut out)? } else { self.acl_log(n, &mut out)? };
                if ok { Zval::Arr(out) } else { Zval::Bool(false) }
            }
        })
    }

    /// redis_read_xinfo_response(): bulk keys followed by bulk, int or array values; a value without
    /// a key is appended
    fn xinfo_read(&mut self, n: i64, out: &mut PhpArray) -> Res<bool> {
        let mut key: Option<Vec<u8>> = None;
        for _ in 0..n.max(0) {
            let (t, len) = self.read_reply_type()?;
            match t {
                b'$' => match (self.read_bulk(len)?, key.take()) {
                    (None, None) => return Ok(false),
                    (None, Some(k)) => out.set_str(&k, Zval::Null),
                    (Some(v), Some(k)) => out.set_str(&k, Zval::Str(v)),
                    (Some(v), None) => key = Some(v),
                },
                b':' => match key.take() {
                    Some(k) => out.set_str(&k, Zval::Long(len)),
                    None => out.push(Zval::Long(len)),
                },
                b'*' => {
                    let mut sub = PhpArray::new();
                    if !self.xinfo_read(len, &mut sub)? {
                        return Ok(false);
                    }
                    match key.take() {
                        Some(k) => out.set_str(&k, Zval::Arr(sub)),
                        None => out.push(Zval::Arr(sub)),
                    }
                }
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    /// redis_read_acl_getuser_reply(): name => bulk string or (nested) array
    fn acl_getuser(&mut self, n: i64, out: &mut PhpArray) -> Res<bool> {
        let mut i = 0;
        while i < n {
            let Some(key) = self.sock_read()? else { return Ok(false) };
            let (t, len) = self.read_reply_type()?;
            match t {
                b'$' => {
                    let Some(v) = self.read_bulk(len)? else { return Ok(false) };
                    out.set_str(&key, Zval::Str(v));
                }
                b'*' => {
                    let lit = self.reply_literal;
                    let v = self.variant_of(format!("*{len}").as_bytes(), lit, false)?;
                    out.set_str(&key, v);
                }
                _ => return Ok(false),
            }
            i += 2;
        }
        Ok(true)
    }

    /// redis_read_acl_log_reply(): entries of name => value pairs
    fn acl_log(&mut self, n: i64, out: &mut PhpArray) -> Res<bool> {
        for _ in 0..n.max(0) {
            let line = self.gets()?;
            if line.first() != Some(&b'*') {
                return Ok(false);
            }
            let m = atol(&line[1..]);
            if m % 2 != 0 {
                return Ok(false);
            }
            let mut entry = PhpArray::new();
            for _ in 0..m / 2 {
                let Some(key) = self.sock_read()? else { return Ok(false) };
                let v = self.read_variant(true)?;
                entry.set_str(&key, v);
            }
            out.push(Zval::Arr(entry));
        }
        Ok(true)
    }

    /// [key, [elements]] of LMPOP / ZMPOP (with [member, score] pairs as member => score)
    fn mpop_reply(&mut self, zset: bool) -> Res<Zval> {
        let Some(n) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
        if n < 0 {
            return Ok(if self.null_mbulk_as_null { Zval::Null } else { Zval::Bool(false) });
        }
        let Some(key) = self.sock_read()? else { return Ok(Zval::Bool(false)) };
        let Some(m) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
        let mut items = PhpArray::new();
        for _ in 0..m.max(0) {
            if zset {
                let Some(2) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
                let mem = self.sock_read()?.unwrap_or_default();
                let score = self.sock_read()?.unwrap_or_default();
                let k = self.unpack(&mem);
                let k = self.zstr(&k);
                items.set(Key::from_bytes(&k), Zval::Double(atof(&score)));
            } else {
                let v = match self.sock_read()? {
                    Some(b) => self.unpack(&b),
                    None => Zval::Bool(false),
                };
                items.push(v);
            }
        }
        Ok(Zval::Arr(PhpArray::list([Zval::Str(key), Zval::Arr(items)])))
    }

    /// redis_read_stream_messages(): n messages [id, [field, value …]] as id => [field => value]
    fn stream_messages(&mut self, n: i64) -> Res<Option<PhpArray>> {
        let mut out = PhpArray::new();
        for _ in 0..n {
            let Some(h) = self.mbulk_header()? else { return Ok(None) };
            if h != 2 {
                return Ok(None);
            }
            let Some(id) = self.sock_read()? else { return Ok(None) };
            let Some(f) = self.mbulk_header()? else { return Ok(None) };
            let mut fields = PhpArray::new();
            if f >= 0 {
                let items = self.mbulk_items(f, false)?;
                let mut it = items.into_iter();
                while let (Some(k), Some(v)) = (it.next(), it.next()) {
                    let v = match v {
                        Zval::Str(b) => self.unpack(&b),
                        v => v,
                    };
                    fields.set(Key::from_bytes(&k.to_bytes()), v);
                }
                out.set(Key::from_bytes(&id), Zval::Arr(fields));
            } else {
                out.set(Key::from_bytes(&id), Zval::Null);
            }
        }
        Ok(Some(out))
    }

    /// XCLAIM's items: messages, or ids (JUSTID)
    fn xclaim_items(&mut self, n: i64) -> Res<Option<PhpArray>> {
        let mut out = PhpArray::new();
        for _ in 0..n {
            let line = self.gets()?;
            match line.first() {
                Some(b'$') => {
                    if let Some(id) = self.read_bulk(atol(&line[1..]))? {
                        out.push(Zval::Str(id));
                    }
                }
                Some(b'*') => {
                    if atol(&line[1..]) != 2 {
                        return Ok(None);
                    }
                    let Some(id) = self.sock_read()? else { return Ok(None) };
                    let Some(f) = self.mbulk_header()? else { return Ok(None) };
                    let mut fields = PhpArray::new();
                    let items = self.mbulk_items(f, false)?;
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        let v = match v {
                            Zval::Str(b) => self.unpack(&b),
                            v => v,
                        };
                        fields.set(Key::from_bytes(&k.to_bytes()), v);
                    }
                    out.set(Key::from_bytes(&id), Zval::Arr(fields));
                }
                _ => return Ok(None),
            }
        }
        Ok(Some(out))
    }

    // ---- the methods ----

    pub(crate) fn dispatch(&mut self, name: &str, a: &mut Args) -> Res<Zval> {
        let m = name.to_ascii_lowercase();
        // the variadic commands that check their argument count themselves
        let min = match m.as_str() {
            "lpush" | "rpush" | "sadd" | "srem" | "zrem" | "smismember" | "zmscore" | "geohash" | "geopos" => 2,
            "geoadd" => 4,
            _ => 0,
        };
        if a.argc < min {
            return Err(Exception { class: "ArgumentCountError", message: format!("Wrong parameter count for Redis::{name}()") });
        }
        if m == "hdel" && a.argc < 2 {
            return Ok(Zval::Bool(false));
        }
        let s = |x: &str| x.as_bytes().to_vec();
        macro_rules! key_cmd {
            ($cmd:expr, $h:expr) => {{
                let k = self.zkey(&a.v[0]);
                self.run(vec![s($cmd), k], $h)
            }};
        }
        match m.as_str() {
            // ---- local ----
            "__construct" => self.construct(&a.v[0]),
            "__destruct" => Ok(Zval::Null),
            "_compress" | "_uncompress" => Ok(a.v[0].clone()),
            "_prefix" => {
                let k = a.v[0].to_bytes();
                Ok(Zval::Str(self.key(&k)))
            }
            "_serialize" | "_pack" => {
                let v = a.v[0].clone();
                Ok(Zval::Str(self.serialize(&v)))
            }
            "_unserialize" => {
                let b = a.v[0].to_bytes();
                if self.serializer == SERIALIZER_NONE {
                    return Ok(Zval::Str(b));
                }
                self.unserialize(&b).ok_or_else(|| Exception::redis("Invalid serialized data, or unserialization error"))
            }
            "_unpack" => {
                let b = a.v[0].to_bytes();
                Ok(self.unpack(&b))
            }
            "clearlasterror" => {
                self.last_error = None;
                Ok(Zval::Bool(true))
            }
            "getlasterror" if self.freed => Err(Exception::redis("Redis server went away")),
            "getlasterror" => Ok(self.last_error.as_ref().map(|e| Zval::Str(e.clone())).unwrap_or(Zval::Null)),
            "gethost" | "getport" | "getdbnum" | "gettimeout" | "getreadtimeout" | "getpersistentid" | "getauth" if (self.freed || !self.has_sock || self.status != Status::Ready) && (self.ensure_connected().is_err() || !self.has_sock) => {
                // redis_sock_get_connected(): false when the socket is not ready (AUTH and SELECT
                // are sent first; a \Redis never connected tries the default server)
                Ok(Zval::Bool(false))
            }
            "getauth" => Ok(self.auth.clone().unwrap_or(Zval::Null)),
            "getdbnum" => Ok(if self.has_sock { Zval::Long(self.dbnum) } else { Zval::Bool(false) }),
            "gethost" => Ok(if self.has_sock { Zval::str(&self.host) } else { Zval::Bool(false) }),
            "getport" => Ok(if self.has_sock { Zval::Long(self.port as i64) } else { Zval::Bool(false) }),
            "gettimeout" => Ok(if self.has_sock { Zval::Double(self.timeout) } else { Zval::Bool(false) }),
            "getreadtimeout" => Ok(if self.has_sock { Zval::Double(self.read_timeout) } else { Zval::Bool(false) }),
            "getpersistentid" => Ok(if !self.has_sock {
                Zval::Bool(false)
            } else {
                match (&self.persistent_id, self.persistent) {
                    (Some(p), true) => Zval::str(p),
                    _ => Zval::Null,
                }
            }),
            "getmode" => Ok(Zval::Long(if self.mode & PIPELINE != 0 { PIPELINE } else { self.mode })),
            "gettransferredbytes" => Ok(Zval::Arr(PhpArray::list([Zval::Long(self.tx), Zval::Long(self.rx)]))),
            "cleartransferredbytes" => {
                self.tx = 0;
                self.rx = 0;
                Ok(Zval::Null)
            }
            "isconnected" => Ok(Zval::Bool(self.conn.is_some())),
            "getoption" => Ok(self.get_option_zval(a.v[0].to_long())),
            "setoption" => {
                let o = a.v[0].to_long();
                let v = a.v[1].clone();
                Ok(Zval::Bool(self.set_option_zval(o, &v)))
            }
            "close" => {
                if self.conn.is_none() {
                    return Ok(Zval::Bool(self.has_sock));
                }
                // redis_sock_disconnect(force, reset mode): a pconnect() stream is closed, not pooled
                self.disconnect(true, true);
                self.callbacks.clear();
                self.pipeline_buf.clear();
                Ok(Zval::Bool(true))
            }
            "connect" | "open" | "pconnect" | "popen" => self.connect_method(a, m.starts_with('p')),

            // ---- transactions ----
            "multi" => self.multi_method(a.v[0].to_long()),
            "pipeline" => {
                if self.mode & MULTI != 0 && self.mode & PIPELINE == 0 {
                    return Err(Exception { class: "Error", message: "Redis::pipeline(): Can't activate pipeline in multi mode!".into() });
                }
                self.mode |= PIPELINE;
                Ok(Zval::Object("Redis".into()))
            }
            "exec" => self.exec_method(),
            "discard" => {
                if self.mode & PIPELINE != 0 {
                    self.pipeline_buf.clear();
                    self.callbacks.clear();
                    self.pipeline_multi = None;
                    self.mode = ATOMIC;
                    return Ok(Zval::Bool(true));
                }
                if self.mode & MULTI != 0 {
                    self.ensure_connected()?;
                    self.send(&command(&[s("DISCARD")]))?;
                    self.mode = ATOMIC;
                    self.callbacks.clear();
                    return self.apply(&H::Bool);
                }
                Ok(Zval::Bool(false))
            }
            "watch" => {
                let keys = self.varkeys(&a.v);
                self.run([vec![s("WATCH")], keys].concat(), H::Watch(true))
            }
            "unwatch" => self.run(vec![s("UNWATCH")], H::Watch(false)),

            // ---- connection and server ----
            "auth" => {
                let creds = a.v[0].clone();
                let mut args = vec![s("AUTH")];
                match &creds {
                    Zval::Arr(x) => {
                        let user = x.get_str("user").or_else(|| x.index(0)).cloned();
                        let pass = x.get_str("pass").or_else(|| x.get_str("password")).or_else(|| x.index(1)).or_else(|| if x.len() == 1 { x.index(0) } else { None }).cloned();
                        match (user, pass) {
                            (Some(u), Some(p)) if x.len() > 1 => {
                                args.push(u.to_bytes());
                                args.push(p.to_bytes());
                            }
                            (_, Some(p)) => args.push(p.to_bytes()),
                            _ => {
                                self.warn("Redis::auth(): Invalid auth credentials");
                                return Ok(Zval::Bool(false));
                            }
                        }
                    }
                    Zval::Null => return Ok(Zval::Bool(false)),
                    v => args.push(v.to_bytes()),
                }
                self.run(args, H::Auth(creds))
            }
            "select" => {
                let db = a.v[0].to_long();
                if db < 0 {
                    return Ok(Zval::Bool(false));
                }
                self.run(vec![s("SELECT"), db.to_string().into_bytes()], H::Select(db))
            }
            "swapdb" => self.run(vec![s("SWAPDB"), a.v[0].to_bytes(), a.v[1].to_bytes()], H::Bool),
            "echo" => self.run(vec![s("ECHO"), a.v[0].to_bytes()], H::Str(false)),
            "ping" => {
                let mut c = vec![s("PING")];
                if !a.v[0].is_null() {
                    c.push(a.v[0].to_bytes());
                }
                self.run(c, H::Custom(Custom::Ping))
            }
            "reset" => {
                let out = self.run(vec![s("RESET")], H::Custom(Custom::Reset))?;
                Ok(out)
            }
            "bgsave" => self.run(vec![s("BGSAVE")], H::Bool),
            "bgrewriteaof" => self.run(vec![s("BGREWRITEAOF")], H::Bool),
            "save" => self.run(vec![s("SAVE")], H::Bool),
            "dbsize" => self.run(vec![s("DBSIZE")], H::Long),
            "lastsave" => self.run(vec![s("LASTSAVE")], H::Long),
            "time" => self.run(vec![s("TIME")], H::Mbulk(false)),
            "role" => self.run(vec![s("ROLE")], H::Variant),
            "flushall" | "flushdb" => {
                let mut c = vec![s(if m == "flushall" { "FLUSHALL" } else { "FLUSHDB" })];
                match &a.v[0] {
                    Zval::Null => {}
                    v if v.truthy() => c.push(s("SYNC")),
                    _ => c.push(s("ASYNC")),
                }
                self.run(c, H::Bool)
            }
            "info" => {
                let mut c = vec![s("INFO")];
                for v in a.v.clone() {
                    c.push(self.zstr(&v));
                }
                self.run(c, H::Info)
            }
            "config" => self.config_method(a),
            "client" => self.client_method(a),
            "command" => {
                let mut c = vec![s("COMMAND")];
                let op = a.v[0].clone();
                if !op.is_null() {
                    c.push(op.to_bytes());
                }
                for v in a.v[1..].to_vec() {
                    match v {
                        Zval::Arr(x) => c.extend(x.values().map(|v| v.to_bytes())),
                        v => c.push(self.zstr(&v)),
                    }
                }
                let opl = op.to_bytes().to_ascii_lowercase();
                let h = match opl.as_slice() {
                    b"count" => H::Long,
                    b"getkeys" | b"list" => H::Mbulk(false),
                    _ => H::Custom(Custom::VariantArray),
                };
                self.run(c, h)
            }
            "slowlog" => {
                let op = a.v[0].to_bytes();
                let mut c = vec![s("SLOWLOG"), op.clone()];
                if op.eq_ignore_ascii_case(b"get") && a.argc > 1 {
                    c.push(a.v[1].to_long().to_string().into_bytes());
                }
                self.run(c, H::Variant)
            }
            "debug" => key_cmd!("DEBUG", H::Str(false)),
            "acl" => {
                let op = a.v[0].to_bytes();
                let mut c = vec![s("ACL"), op.clone()];
                for v in a.v[1..].to_vec() {
                    c.push(self.zstr(&v));
                }
                let h = match op.to_ascii_lowercase().as_slice() {
                    b"whoami" | b"genpass" | b"dryrun" => H::Str(false),
                    b"getuser" => H::Custom(Custom::AclGetuser),
                    b"log" if a.v.get(1).is_some_and(|v| v.to_bytes().eq_ignore_ascii_case(b"reset")) => H::Bool,
                    b"log" => H::Custom(Custom::AclLog),
                    b"load" | b"save" | b"setuser" => H::Bool,
                    b"deluser" => H::Long,
                    _ => H::Variant,
                };
                self.run(c, h)
            }
            "failover" => {
                let mut c = vec![s("FAILOVER")];
                if let Zval::Arr(to) = &a.v[0] {
                    let host = to.get_str("host").cloned();
                    let port = to.get_str("port").cloned();
                    match (host, port) {
                        (Some(h), Some(p)) => {
                            c.push(s("TO"));
                            c.push(h.to_bytes());
                            c.push(p.to_long().to_string().into_bytes());
                            if to.get_str("force").is_some_and(|f| f.truthy()) {
                                c.push(s("FORCE"));
                            }
                        }
                        _ => {
                            self.warn("Redis::failover(): host and port must be provided!");
                            return Ok(Zval::Bool(false));
                        }
                    }
                }
                if a.v[1].truthy() {
                    c.push(s("ABORT"));
                }
                if a.v[2].to_long() > 0 {
                    c.push(s("TIMEOUT"));
                    c.push(a.v[2].to_long().to_string().into_bytes());
                }
                self.run(c, H::Bool)
            }
            "slaveof" | "replicaof" => {
                let mut c = vec![s(if m == "slaveof" { "SLAVEOF" } else { "REPLICAOF" })];
                if a.argc >= 2 && !a.v[0].is_null() {
                    c.push(a.v[0].to_bytes());
                    c.push(a.v[1].to_long().to_string().into_bytes());
                } else {
                    c.push(s("NO"));
                    c.push(s("ONE"));
                }
                self.run(c, H::Bool)
            }
            "wait" => self.run(vec![s("WAIT"), a.v[0].to_bytes(), a.v[1].to_bytes()], H::Long),
            "waitaof" => self.run(vec![s("WAITAOF"), a.v[0].to_bytes(), a.v[1].to_bytes(), a.v[2].to_bytes()], H::Variant),
            "publish" => {
                let ch = self.zkey(&a.v[0]);
                let msg = a.v[1].to_bytes();
                self.run(vec![s("PUBLISH"), ch, msg], H::Long)
            }
            "pubsub" => {
                let op = a.v[0].to_bytes();
                let mut c = vec![s("PUBSUB"), op.clone()];
                let opl = op.to_ascii_lowercase();
                match opl.as_slice() {
                    b"numsub" | b"shardnumsub" => {
                        if let Zval::Arr(x) = &a.v[1] {
                            for v in x.values().cloned().collect::<Vec<_>>() {
                                c.push(self.zkey(&v));
                            }
                        }
                        self.run(c, H::Zipped(false, Decode::Int))
                    }
                    b"numpat" => self.run(c, H::Long),
                    _ => {
                        if !a.v[1].is_null() {
                            let p = self.zkey(&a.v[1]);
                            c.push(p);
                        }
                        self.run(c, H::Variant)
                    }
                }
            }
            "unsubscribe" | "punsubscribe" | "sunsubscribe" => {
                let mut c = vec![s(&m.to_ascii_uppercase())];
                let chans: Vec<Zval> = a.v[0].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                for v in &chans {
                    c.push(self.zkey(v));
                }
                self.run(c, H::Custom(Custom::Unsubscribe(chans.len())))
            }
            "subscribe" | "psubscribe" | "ssubscribe" => Err(Exception { class: "Error", message: format!("Redis::{name}() needs a callback: use Redis::subscribe_with()") }),
            "rawcommand" => {
                let mut c = vec![a.v[0].to_bytes()];
                for v in &a.v[1..] {
                    if matches!(v, Zval::Arr(_) | Zval::Object(_)) {
                        self.warn("Redis::rawcommand(): Raw command arguments must be scalar values!");
                        return Ok(Zval::Bool(false));
                    }
                    c.push(v.to_bytes());
                }
                self.run(c, H::Variant)
            }

            // ---- scripting ----
            "eval" | "eval_ro" | "evalsha" | "evalsha_ro" => {
                let cmd = m.to_ascii_uppercase();
                let mut c = vec![s(&cmd), a.v[0].to_bytes()];
                let nkeys = a.v[2].to_long();
                c.push(nkeys.to_string().into_bytes());
                if let Zval::Arr(x) = a.v[1].clone() {
                    for (i, v) in x.values().enumerate() {
                        if (i as i64) < nkeys {
                            c.push(self.zkey(v));
                        } else {
                            c.push(self.zstr(v));
                        }
                    }
                }
                self.run(c, H::Variant)
            }
            "script" => {
                let mut c = vec![s("SCRIPT"), a.v[0].to_bytes().to_ascii_uppercase()];
                for v in a.v[1..].to_vec() {
                    c.push(self.zstr(&v));
                }
                self.run(c, H::Variant)
            }
            "fcall" | "fcall_ro" => {
                let mut c = vec![s(&m.to_ascii_uppercase()), a.v[0].to_bytes()];
                let keys: Vec<Zval> = a.v[1].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                c.push(keys.len().to_string().into_bytes());
                for k in &keys {
                    c.push(self.zkey(k));
                }
                for v in a.v[2].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Variant)
            }
            "function" => {
                let op = a.v[0].to_bytes();
                let mut c = vec![s("FUNCTION"), op.clone()];
                for v in a.v[1..].to_vec() {
                    c.push(self.zstr(&v));
                }
                let h = match op.to_ascii_lowercase().as_slice() {
                    b"load" | b"dump" => H::Str(false),
                    b"list" | b"stats" => H::Custom(Custom::Function),
                    b"delete" | b"flush" | b"restore" | b"kill" => H::Bool,
                    _ => H::Variant,
                };
                self.run(c, h)
            }

            // ---- strings ----
            "get" => key_cmd!("GET", H::Str(true)),
            "getdel" => key_cmd!("GETDEL", H::Str(true)),
            "getset" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s("GETSET"), k, v], H::Str(true))
            }
            "getex" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("GETEX"), k];
                if let Zval::Arr(o) = a.v[1].clone() {
                    let mut exp: Option<(Vec<u8>, i64)> = None;
                    let mut persist = false;
                    for (key, v) in o.iter() {
                        match key {
                            Key::Str(k) => {
                                let up = k.to_ascii_uppercase();
                                if matches!(up.as_slice(), b"EX" | b"PX" | b"EXAT" | b"PXAT") {
                                    exp = Some((k.clone(), v.to_long()));
                                } else if up == b"PERSIST" {
                                    persist = v.truthy();
                                }
                            }
                            Key::Int(_) => {
                                if v.to_bytes().eq_ignore_ascii_case(b"PERSIST") {
                                    persist = true;
                                }
                            }
                        }
                    }
                    if let Some((k, n)) = exp {
                        c.push(k);
                        c.push(n.to_string().into_bytes());
                    } else if persist {
                        c.push(s("PERSIST"));
                    }
                }
                self.run(c, H::Str(true))
            }
            "getrange" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("GETRANGE"), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Str(false))
            }
            "setrange" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("SETRANGE"), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Long)
            }
            "getbit" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("GETBIT"), k, a.v[1].to_bytes()], H::Long)
            }
            "setbit" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("SETBIT"), k, a.v[1].to_bytes(), s(if a.v[2].truthy() { "1" } else { "0" })], H::Long)
            }
            "strlen" => key_cmd!("STRLEN", H::Long),
            "append" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s("APPEND"), k, v], H::Long)
            }
            "incr" | "decr" => {
                let k = self.zkey(&a.v[0]);
                let by = a.v[1].to_long();
                let up = m.to_ascii_uppercase();
                if by == 1 {
                    self.run(vec![s(&up), k], H::Long)
                } else {
                    self.run(vec![s(&format!("{up}BY")), k, by.to_string().into_bytes()], H::Long)
                }
            }
            "incrby" | "decrby" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes()], H::Long)
            }
            "incrbyfloat" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("INCRBYFLOAT"), k, fmt_g17(a.v[1].to_double()).into_bytes()], H::Double)
            }
            "bitcount" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("BITCOUNT"), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                if a.v[3].truthy() {
                    c.push(s("BIT"));
                }
                self.run(c, H::Long)
            }
            "bitpos" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("BITPOS"), k, s(if a.v[1].truthy() { "1" } else { "0" })];
                if a.argc > 2 {
                    c.push(a.v[2].to_bytes());
                }
                if a.argc > 3 {
                    c.push(a.v[3].to_bytes());
                }
                if a.argc > 4 && a.v[4].truthy() {
                    c.push(s("BIT"));
                }
                self.run(c, H::Long)
            }
            "bitop" => {
                let mut c = vec![s("BITOP"), a.v[0].to_bytes()];
                for v in a.v[1..].to_vec() {
                    c.push(self.zkey(&v));
                }
                self.run(c, H::Long)
            }
            "lcs" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                let mut c = vec![s("LCS"), k1, k2];
                if let Zval::Arr(o) = &a.v[2] {
                    let flag = |n: &str| o.iter().any(|(k, v)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(n.as_bytes())) && v.truthy() || matches!(k, Key::Int(_)) && v.to_bytes().eq_ignore_ascii_case(n.as_bytes()));
                    if flag("len") {
                        c.push(s("LEN"));
                    }
                    if flag("idx") {
                        c.push(s("IDX"));
                    }
                    if flag("withmatchlen") {
                        c.push(s("WITHMATCHLEN"));
                    }
                    if let Some(n) = o.iter().find(|(k, _)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(b"minmatchlen"))).map(|(_, v)| v.to_long()) {
                        c.push(s("MINMATCHLEN"));
                        c.push(n.to_string().into_bytes());
                    }
                }
                self.run(c, H::Variant)
            }
            "mget" => {
                let Zval::Arr(keys) = a.v[0].clone() else { return Ok(Zval::Bool(false)) };
                if keys.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s("MGET")];
                for k in keys.values() {
                    c.push(self.zkey(k));
                }
                self.run(c, H::Mbulk(true))
            }
            "mset" | "msetnx" => {
                let Zval::Arr(kv) = a.v[0].clone() else { return Ok(Zval::Bool(false)) };
                if kv.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s(&m.to_ascii_uppercase())];
                for (k, v) in kv.iter() {
                    c.push(self.key(&k.to_bytes()));
                    c.push(self.pack(v));
                }
                self.run(c, if m == "mset" { H::Bool } else { H::One })
            }
            "set" => self.set_method(a),
            "setex" | "psetex" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[2].clone());
                self.run(vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes(), v], H::Bool)
            }
            "setnx" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s("SETNX"), k, v], H::One)
            }

            // ---- keys ----
            "del" | "delete" | "unlink" | "exists" | "touch" => {
                let keys = self.varkeys(&a.v);
                if keys.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let cmd = match m.as_str() {
                    "delete" => "DEL",
                    x => &x.to_ascii_uppercase(),
                };
                self.run([vec![s(cmd)], keys].concat(), H::Long)
            }
            "expire" | "pexpire" | "expireat" | "pexpireat" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes()];
                if !a.v[2].is_null() {
                    let mode = a.v[2].to_bytes();
                    if !matches!(mode.to_ascii_uppercase().as_slice(), b"NX" | b"XX" | b"GT" | b"LT") {
                        self.warn(format!("Redis::{name}(): Unknown expiration modifier '{}'", String::from_utf8_lossy(&mode)));
                        return Ok(Zval::Bool(false));
                    }
                    c.push(mode);
                }
                self.run(c, H::One)
            }
            "expiretime" => key_cmd!("EXPIRETIME", H::Long),
            "pexpiretime" => key_cmd!("PEXPIRETIME", H::Long),
            "ttl" => key_cmd!("TTL", H::Long),
            "pttl" => key_cmd!("PTTL", H::Long),
            "persist" => key_cmd!("PERSIST", H::One),
            "type" => key_cmd!("TYPE", H::Type),
            "dump" => key_cmd!("DUMP", H::Str(false)),
            "keys" => key_cmd!("KEYS", H::Mbulk(false)),
            "randomkey" => self.run(vec![s("RANDOMKEY")], H::Str(false)),
            "rename" | "renamenx" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                self.run(vec![s(&m.to_ascii_uppercase()), k1, k2], if m == "rename" { H::Bool } else { H::One })
            }
            "move" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("MOVE"), k, a.v[1].to_bytes()], H::One)
            }
            "copy" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                let mut c = vec![s("COPY"), k1, k2];
                if let Zval::Arr(o) = &a.v[2] {
                    if let Some(db) = o.iter().find(|(k, _)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(b"db"))).map(|(_, v)| v.to_long()) {
                        c.push(s("DB"));
                        c.push(db.to_string().into_bytes());
                    }
                    if o.iter().any(|(k, v)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(b"replace")) && v.truthy()) {
                        c.push(s("REPLACE"));
                    }
                }
                self.run(c, H::One)
            }
            "object" => {
                let sub = a.v[0].to_bytes();
                let k = self.zkey(&a.v[1]);
                let h = if sub.eq_ignore_ascii_case(b"encoding") {
                    H::Str(false)
                } else if sub.eq_ignore_ascii_case(b"refcount") || sub.eq_ignore_ascii_case(b"idletime") {
                    H::Long
                } else {
                    self.warn("Redis::object(): Invalid subcommand sent to OBJECT");
                    return Ok(Zval::Bool(false));
                };
                self.run(vec![s("OBJECT"), sub, k], h)
            }
            "restore" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("RESTORE"), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                if let Zval::Arr(o) = a.v[3].clone() {
                    let (mut replace, mut absttl) = (false, false);
                    let mut idle = None;
                    let mut freq = None;
                    for (key, v) in o.iter() {
                        match key {
                            Key::Str(k) if k.eq_ignore_ascii_case(b"IDLETIME") => idle = Some(v.to_long()),
                            Key::Str(k) if k.eq_ignore_ascii_case(b"FREQ") => freq = Some(v.to_long()),
                            Key::Str(k) => self.warn(format!("Redis::restore(): Unknown RESTORE option '{}'", String::from_utf8_lossy(k))),
                            Key::Int(_) => {
                                let t = v.to_bytes();
                                if t.eq_ignore_ascii_case(b"REPLACE") {
                                    replace = true;
                                } else if t.eq_ignore_ascii_case(b"ABSTTL") {
                                    absttl = true;
                                } else {
                                    self.warn(format!("Redis::restore(): Unknown RESTORE option '{}'", String::from_utf8_lossy(&t)));
                                }
                            }
                        }
                    }
                    if replace {
                        c.push(s("REPLACE"));
                    }
                    if absttl {
                        c.push(s("ABSTTL"));
                    }
                    if let Some(i) = idle {
                        c.push(s("IDLETIME"));
                        c.push(i.to_string().into_bytes());
                    }
                    if let Some(f) = freq {
                        c.push(s("FREQ"));
                        c.push(f.to_string().into_bytes());
                    }
                }
                self.run(c, H::Bool)
            }
            "migrate" => {
                let mut c = vec![s("MIGRATE"), a.v[0].to_bytes(), a.v[1].to_bytes()];
                let keys: Option<Vec<Zval>> = a.v[2].as_array().map(|x| x.values().cloned().collect());
                match &keys {
                    Some(_) => c.push(vec![]),
                    None => {
                        let k = self.zkey(&a.v[2]);
                        c.push(k);
                    }
                }
                c.push(a.v[3].to_bytes());
                c.push(a.v[4].to_bytes());
                if a.v[5].truthy() {
                    c.push(s("COPY"));
                }
                if a.v[6].truthy() {
                    c.push(s("REPLACE"));
                }
                match &a.v[7] {
                    Zval::Arr(cr) if cr.len() == 2 => {
                        c.push(s("AUTH2"));
                        c.extend(cr.values().map(|v| v.to_bytes()));
                    }
                    Zval::Arr(cr) if cr.len() == 1 => {
                        c.push(s("AUTH"));
                        c.extend(cr.values().map(|v| v.to_bytes()));
                    }
                    Zval::Null | Zval::Arr(_) => {}
                    v => {
                        c.push(s("AUTH"));
                        c.push(v.to_bytes());
                    }
                }
                if let Some(keys) = keys {
                    c.push(s("KEYS"));
                    for k in &keys {
                        c.push(self.zkey(k));
                    }
                }
                self.run(c, H::Bool)
            }
            "scan" | "sscan" | "hscan" | "zscan" => self.scan_method(&m, a),
            "sort" | "sort_ro" => self.sort_method(&m, a),
            "sortasc" | "sortascalpha" | "sortdesc" | "sortdescalpha" => self.sort_legacy(&m, a),

            // ---- hashes ----
            "hdel" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("HDEL"), k];
                for v in &a.v[1..] {
                    c.push(v.to_bytes());
                }
                self.run(c, H::Long)
            }
            "hexists" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("HEXISTS"), k, a.v[1].to_bytes()], H::One)
            }
            "hget" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("HGET"), k, a.v[1].to_bytes()], H::Str(true))
            }
            "hgetall" => key_cmd!("HGETALL", H::Zipped(false, Decode::Unpack)),
            "hkeys" => key_cmd!("HKEYS", H::Mbulk(false)),
            "hvals" => key_cmd!("HVALS", H::Mbulk(true)),
            "hlen" => key_cmd!("HLEN", H::Long),
            "hincrby" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("HINCRBY"), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Long)
            }
            "hincrbyfloat" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("HINCRBYFLOAT"), k, a.v[1].to_bytes(), fmt_g17(a.v[2].to_double()).into_bytes()], H::Double)
            }
            "hmget" => {
                let k = self.zkey(&a.v[0]);
                let Zval::Arr(f) = a.v[1].clone() else { return Ok(Zval::Bool(false)) };
                let fields: Vec<Zval> = f.values().filter(|v| matches!(v, Zval::Str(b) if !b.is_empty()) || matches!(v, Zval::Long(_))).cloned().collect();
                if fields.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s("HMGET"), k];
                c.extend(fields.iter().map(|f| f.to_bytes()));
                self.run(c, H::Assoc(fields))
            }
            "hmset" => {
                let k = self.zkey(&a.v[0]);
                let Zval::Arr(f) = a.v[1].clone() else { return Ok(Zval::Bool(false)) };
                if f.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s("HMSET"), k];
                for (fk, v) in f.iter() {
                    c.push(fk.to_bytes());
                    c.push(self.pack(v));
                }
                self.run(c, H::Bool)
            }
            "hset" => self.hset_method(a),
            "hsetnx" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[2].clone());
                self.run(vec![s("HSETNX"), k, a.v[1].to_bytes(), v], H::One)
            }
            "hstrlen" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("HSTRLEN"), k, a.v[1].to_bytes()], H::Long)
            }
            "hrandfield" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("HRANDFIELD"), k];
                let mut h = H::Str(false);
                if let Zval::Arr(o) = &a.v[1] {
                    let count = o.get_str("count").map(|v| v.to_long()).filter(|n| *n != 0);
                    let withvalues = o.get_str("withvalues").is_some_and(|v| v.truthy());
                    if let Some(n) = count {
                        c.push(n.to_string().into_bytes());
                        h = H::Mbulk(false);
                        if withvalues {
                            c.push(s("WITHVALUES"));
                            h = H::Zipped(false, Decode::Unpack);
                        }
                    }
                }
                self.run(c, h)
            }

            // ---- lists ----
            "blpop" | "brpop" | "bzpopmax" | "bzpopmin" => {
                let mut c = vec![s(&m.to_ascii_uppercase())];
                match a.v[0].clone() {
                    Zval::Arr(keys) => {
                        for k in keys.values() {
                            c.push(self.zkey(k));
                        }
                        c.push(timeout_arg(&a.v[1]));
                    }
                    first => {
                        let mut all = vec![first, a.v[1].clone()];
                        all.extend(a.v[2..].iter().cloned());
                        let last = all.pop().unwrap();
                        for k in &all {
                            c.push(self.zkey(k));
                        }
                        c.push(timeout_arg(&last));
                    }
                }
                self.run(c, H::Mbulk(true))
            }
            "brpoplpush" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                self.run(vec![s("BRPOPLPUSH"), k1, k2, timeout_arg(&a.v[2])], H::Str(true))
            }
            "rpoplpush" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                self.run(vec![s("RPOPLPUSH"), k1, k2], H::Str(true))
            }
            "lmove" | "blmove" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k1, k2, a.v[2].to_bytes(), a.v[3].to_bytes()];
                if m == "blmove" {
                    c.push(fmt_g17(a.v[4].to_double()).into_bytes());
                }
                self.run(c, H::Str(true))
            }
            "lmpop" | "blmpop" | "zmpop" | "bzmpop" => {
                let blocking = m.starts_with('b');
                let off = blocking as usize;
                let mut c = vec![s(&m.to_ascii_uppercase())];
                if blocking {
                    c.push(fmt_g17(a.v[0].to_double()).into_bytes());
                }
                let keys: Vec<Zval> = a.v[off].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                c.push(keys.len().to_string().into_bytes());
                for k in &keys {
                    c.push(self.zkey(k));
                }
                c.push(a.v[off + 1].to_bytes());
                let count = a.v[off + 2].to_long();
                if count != 1 {
                    c.push(s("COUNT"));
                    c.push(count.to_string().into_bytes());
                }
                self.run(c, H::Custom(Custom::Mpop(m.ends_with("zmpop"))))
            }
            "linsert" => {
                let k = self.zkey(&a.v[0]);
                let p = self.pack(&a.v[2].clone());
                let v = self.pack(&a.v[3].clone());
                self.run(vec![s("LINSERT"), k, a.v[1].to_bytes(), p, v], H::Long)
            }
            "llen" => key_cmd!("LLEN", H::Long),
            "lpop" | "rpop" | "spop" => {
                let k = self.zkey(&a.v[0]);
                let n = a.v[1].to_long();
                let cmd = s(&m.to_ascii_uppercase());
                if n == 0 && a.argc < 2 || n == 0 && m != "spop" {
                    self.run(vec![cmd, k], H::Str(true))
                } else {
                    self.run(vec![cmd, k, n.to_string().into_bytes()], H::Mbulk(true))
                }
            }
            "srandmember" => {
                let k = self.zkey(&a.v[0]);
                if a.argc < 2 {
                    self.run(vec![s("SRANDMEMBER"), k], H::Str(true))
                } else {
                    self.run(vec![s("SRANDMEMBER"), k, a.v[1].to_bytes()], H::Mbulk(true))
                }
            }
            "lpos" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                let mut c = vec![s("LPOS"), k, v];
                let mut count = false;
                if let Zval::Arr(o) = &a.v[2] {
                    for name in ["RANK", "COUNT", "MAXLEN"] {
                        if let Some(x) = o.iter().find(|(k, _)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(name.as_bytes()))).map(|(_, v)| v.to_long()) {
                            c.push(s(name));
                            c.push(x.to_string().into_bytes());
                            count |= name == "COUNT";
                        }
                    }
                }
                self.run(c, H::Lpos(count))
            }
            "lpush" | "rpush" | "sadd" | "srem" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k];
                for v in a.v[1..].to_vec() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Long)
            }
            "lpushx" | "rpushx" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s(&m.to_ascii_uppercase()), k, v], H::Long)
            }
            "lset" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[2].clone());
                self.run(vec![s("LSET"), k, a.v[1].to_bytes(), v], H::Bool)
            }
            "lindex" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("LINDEX"), k, a.v[1].to_bytes()], H::Str(true))
            }
            "lrange" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("LRANGE"), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Mbulk(true))
            }
            "lrem" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s("LREM"), k, a.v[2].to_bytes(), v], H::Long)
            }
            "ltrim" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s("LTRIM"), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Bool)
            }

            // ---- sets ----
            "saddarray" => {
                let k = self.zkey(&a.v[0]);
                let Zval::Arr(vals) = a.v[1].clone() else { return Ok(Zval::Bool(false)) };
                if vals.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s("SADD"), k];
                for v in vals.values() {
                    c.push(self.pack(v));
                }
                self.run(c, H::Long)
            }
            "sdiff" | "sinter" | "sunion" | "sdiffstore" | "sinterstore" | "sunionstore" => {
                let keys = self.varkeys(&a.v);
                let h = if m.ends_with("store") { H::Long } else { H::Mbulk(true) };
                self.run([vec![s(&m.to_ascii_uppercase())], keys].concat(), h)
            }
            "sintercard" | "zintercard" => {
                let keys: Vec<Zval> = a.v[0].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                if keys.is_empty() {
                    return Ok(Zval::Bool(false));
                }
                let mut c = vec![s(&m.to_ascii_uppercase()), keys.len().to_string().into_bytes()];
                for k in &keys {
                    c.push(self.zkey(k));
                }
                let lim = a.v[1].to_long();
                if lim > 0 {
                    c.push(s("LIMIT"));
                    c.push(lim.to_string().into_bytes());
                }
                self.run(c, H::Long)
            }
            "smembers" => key_cmd!("SMEMBERS", H::Mbulk(true)),
            "smismember" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("SMISMEMBER"), k];
                for v in a.v[1..].to_vec() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Variant)
            }
            "smove" => {
                let k1 = self.zkey(&a.v[0]);
                let k2 = self.zkey(&a.v[1]);
                let v = self.pack(&a.v[2].clone());
                self.run(vec![s("SMOVE"), k1, k2, v], H::One)
            }
            "scard" => key_cmd!("SCARD", H::Long),
            "sismember" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s("SISMEMBER"), k, v], H::One)
            }

            // ---- sorted sets ----
            "zadd" => self.zadd_method(a),
            "zcard" => key_cmd!("ZCARD", H::Long),
            "zcount" | "zlexcount" | "zremrangebyscore" | "zremrangebylex" | "zremrangebyrank" => {
                let k = self.zkey(&a.v[0]);
                self.run(vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes(), a.v[2].to_bytes()], H::Long)
            }
            "zincrby" => {
                let k = self.zkey(&a.v[0]);
                let mem = self.pack(&a.v[2].clone());
                self.run(vec![s("ZINCRBY"), k, fmt_g17(a.v[1].to_double()).into_bytes(), mem], H::Double)
            }
            "zmscore" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("ZMSCORE"), k];
                for v in a.v[1..].to_vec() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Custom(Custom::Doubles))
            }
            "zpopmax" | "zpopmin" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k];
                if !a.v[1].is_null() {
                    c.push(a.v[1].to_long().to_string().into_bytes());
                }
                self.run(c, H::Zipped(true, Decode::Double))
            }
            "zrange" | "zrangestore" => self.zrange_method(&m, a),
            "zrangebylex" | "zrevrangebylex" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                let (off, cnt) = (a.v[3].to_long(), a.v[4].to_long());
                if a.argc > 3 && !(off == -1 && cnt == -1) {
                    c.push(s("LIMIT"));
                    c.push(off.to_string().into_bytes());
                    c.push(cnt.to_string().into_bytes());
                }
                self.run(c, H::Mbulk(true))
            }
            "zrangebyscore" | "zrevrangebyscore" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                let mut withscores = false;
                match &a.v[3] {
                    Zval::Arr(o) => {
                        for (key, v) in o.iter() {
                            let Key::Str(kk) = key else { continue };
                            if kk.eq_ignore_ascii_case(b"withscores") {
                                withscores = v.truthy();
                            } else if kk.eq_ignore_ascii_case(b"limit") {
                                if let Zval::Arr(l) = v
                                    && l.len() == 2
                                {
                                    c.push(s("LIMIT"));
                                    c.push(l.index(0).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
                                    c.push(l.index(1).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
                                }
                            }
                        }
                    }
                    v => withscores = v.truthy(),
                }
                if withscores {
                    c.push(s("WITHSCORES"));
                }
                self.run(c, if withscores { H::Zipped(true, Decode::Double) } else { H::Mbulk(true) })
            }
            "zrandmember" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("ZRANDMEMBER"), k];
                let mut h = H::Str(true);
                if let Zval::Arr(o) = &a.v[1] {
                    if let Some(n) = o.get_str("count").map(|v| v.to_long()).filter(|n| *n != 0) {
                        c.push(n.to_string().into_bytes());
                        h = H::Mbulk(true);
                        if o.get_str("withscores").is_some_and(|v| v.truthy()) {
                            c.push(s("WITHSCORES"));
                            h = H::Zipped(true, Decode::Double);
                        }
                    }
                }
                self.run(c, h)
            }
            "zrank" | "zrevrank" | "zscore" => {
                let k = self.zkey(&a.v[0]);
                let v = self.pack(&a.v[1].clone());
                self.run(vec![s(&m.to_ascii_uppercase()), k, v], if m == "zscore" { H::Double } else { H::Long })
            }
            "zrem" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("ZREM"), k];
                for v in a.v[1..].to_vec() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Long)
            }
            "zrevrange" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("ZREVRANGE"), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                let ws = a.v[3].truthy() || matches!(&a.v[3], Zval::Arr(o) if o.get_str("withscores").is_some_and(|v| v.truthy()));
                if ws {
                    c.push(s("WITHSCORES"));
                }
                self.run(c, if ws { H::Zipped(true, Decode::Double) } else { H::Mbulk(true) })
            }
            "zdiff" => {
                let keys: Vec<Zval> = a.v[0].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                let mut c = vec![s("ZDIFF"), keys.len().to_string().into_bytes()];
                for k in &keys {
                    c.push(self.zkey(k));
                }
                let ws = matches!(&a.v[1], Zval::Arr(o) if o.get_str("withscores").is_some_and(|v| v.truthy()));
                if ws {
                    c.push(s("WITHSCORES"));
                }
                self.run(c, if ws { H::Zipped(true, Decode::Double) } else { H::Mbulk(true) })
            }
            "zdiffstore" => {
                let d = self.zkey(&a.v[0]);
                let keys: Vec<Zval> = a.v[1].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                let mut c = vec![s("ZDIFFSTORE"), d, keys.len().to_string().into_bytes()];
                for k in &keys {
                    c.push(self.zkey(k));
                }
                self.run(c, H::Long)
            }
            "zinter" | "zunion" => {
                let keys: Vec<Zval> = a.v[0].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                let mut c = vec![s(&m.to_ascii_uppercase()), keys.len().to_string().into_bytes()];
                for k in &keys {
                    c.push(self.zkey(k));
                }
                if let Zval::Arr(w) = &a.v[1] {
                    c.push(s("WEIGHTS"));
                    for x in w.values() {
                        c.push(weight(x));
                    }
                }
                let mut ws = false;
                if let Zval::Arr(o) = &a.v[2] {
                    if let Some(agg) = o.get_str("aggregate") {
                        c.push(s("AGGREGATE"));
                        c.push(agg.to_bytes());
                    }
                    ws = o.get_str("withscores").is_some_and(|v| v.truthy());
                }
                if ws {
                    c.push(s("WITHSCORES"));
                }
                self.run(c, if ws { H::Zipped(true, Decode::Double) } else { H::Mbulk(true) })
            }
            "zinterstore" | "zunionstore" => {
                let d = self.zkey(&a.v[0]);
                let keys: Vec<Zval> = a.v[1].as_array().map(|x| x.values().cloned().collect()).unwrap_or_default();
                let mut c = vec![s(&m.to_ascii_uppercase()), d, keys.len().to_string().into_bytes()];
                for k in &keys {
                    c.push(self.zkey(k));
                }
                if let Zval::Arr(w) = &a.v[2] {
                    c.push(s("WEIGHTS"));
                    for x in w.values() {
                        c.push(weight(x));
                    }
                }
                if !a.v[3].is_null() {
                    c.push(s("AGGREGATE"));
                    c.push(a.v[3].to_bytes());
                }
                self.run(c, H::Long)
            }

            // ---- HyperLogLog ----
            "pfadd" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("PFADD"), k];
                for v in a.v[1].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(self.pack(&v));
                }
                self.run(c, H::Long)
            }
            "pfcount" => {
                let mut c = vec![s("PFCOUNT")];
                match a.v[0].clone() {
                    Zval::Arr(x) => {
                        for k in x.values() {
                            c.push(self.zkey(k));
                        }
                    }
                    k => c.push(self.zkey(&k)),
                }
                self.run(c, H::Long)
            }
            "pfmerge" => {
                let d = self.zkey(&a.v[0]);
                let mut c = vec![s("PFMERGE"), d];
                for k in a.v[1].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(self.zkey(&k));
                }
                self.run(c, H::Bool)
            }

            // ---- geo ----
            "geoadd" => {
                let k = self.zkey(&a.v[0]);
                let mut rest: Vec<Zval> = a.v[1..].to_vec();
                let mut opts = vec![];
                if let Some(Zval::Arr(o)) = rest.last().cloned() {
                    rest.pop();
                    for v in o.values() {
                        let t = v.to_bytes().to_ascii_uppercase();
                        if matches!(t.as_slice(), b"NX" | b"XX" | b"CH") {
                            opts.push(t);
                        }
                    }
                }
                if rest.len() % 3 != 0 {
                    return Err(Exception { class: "ValueError", message: "Redis::geoadd(): Argument #3 ($lat) must be a valid latitude".into() });
                }
                let mut c = vec![s("GEOADD"), k];
                c.extend(opts);
                for t in rest.chunks(3) {
                    c.push(t[0].to_bytes());
                    c.push(t[1].to_bytes());
                    c.push(self.pack(&t[2]));
                }
                self.run(c, H::Long)
            }
            "geodist" => {
                let k = self.zkey(&a.v[0]);
                let p1 = self.pack(&a.v[1].clone());
                let p2 = self.pack(&a.v[2].clone());
                let mut c = vec![s("GEODIST"), k, p1, p2];
                if !a.v[3].is_null() {
                    c.push(a.v[3].to_bytes());
                }
                self.run(c, H::Double)
            }
            "geohash" | "geopos" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k];
                for v in a.v[1..].to_vec() {
                    c.push(self.pack(&v));
                }
                self.run(c, if m == "geohash" { H::Mbulk(false) } else { H::Variant })
            }
            "georadius" | "georadius_ro" | "georadiusbymember" | "georadiusbymember_ro" => self.georadius_method(&m, a),
            "geosearch" | "geosearchstore" => self.geosearch_method(&m, a),

            // ---- streams ----
            "xack" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XACK"), k, a.v[1].to_bytes()];
                for v in a.v[2].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(v.to_bytes());
                }
                self.run(c, H::Long)
            }
            "xadd" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XADD"), k];
                if a.v[5].truthy() {
                    c.push(s("NOMKSTREAM"));
                }
                let maxlen = a.v[3].to_long();
                if maxlen > 0 {
                    c.push(s("MAXLEN"));
                    if a.v[4].truthy() {
                        c.push(s("~"));
                    }
                    c.push(maxlen.to_string().into_bytes());
                }
                c.push(a.v[1].to_bytes());
                let Zval::Arr(fields) = a.v[2].clone() else { return Ok(Zval::Bool(false)) };
                for (f, v) in fields.iter() {
                    c.push(f.to_bytes());
                    c.push(self.pack(v));
                }
                self.run(c, H::Variant)
            }
            "xautoclaim" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XAUTOCLAIM"), k, a.v[1].to_bytes(), a.v[2].to_bytes(), a.v[3].to_bytes(), a.v[4].to_bytes()];
                let count = a.v[5].to_long();
                if count > 0 {
                    c.push(s("COUNT"));
                    c.push(count.to_string().into_bytes());
                }
                let justid = a.v[6].truthy();
                if justid {
                    c.push(s("JUSTID"));
                }
                // phpredis 6.1 counts COUNT's value into the header: a command the server waits on
                let n = 6 + if count > 0 { count as usize + 1 } else { 0 } + justid as usize;
                if n != c.len() {
                    return self.run_raw(raw_command(n, &c), H::Custom(Custom::XAutoClaim));
                }
                self.run(c, H::Custom(Custom::XAutoClaim))
            }
            "xclaim" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XCLAIM"), k, a.v[1].to_bytes(), a.v[2].to_bytes(), a.v[3].to_bytes()];
                for v in a.v[4].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(v.to_bytes());
                }
                if let Zval::Arr(o) = &a.v[5] {
                    // get_xclaim_options(): IDLE or TIME, RETRYCOUNT, FORCE, JUSTID in this order
                    let (mut idle, mut retry, mut force, mut justid) = (None, None, false, false);
                    for (key, v) in o.iter() {
                        match key {
                            Key::Str(kk) if kk.eq_ignore_ascii_case(b"IDLE") || kk.eq_ignore_ascii_case(b"TIME") => idle = Some((kk.to_ascii_uppercase(), v.to_long())),
                            Key::Str(kk) if kk.eq_ignore_ascii_case(b"RETRYCOUNT") => retry = Some(v.to_long()),
                            Key::Int(_) if v.to_bytes().eq_ignore_ascii_case(b"FORCE") => force = true,
                            Key::Int(_) if v.to_bytes().eq_ignore_ascii_case(b"JUSTID") => justid = true,
                            _ => {}
                        }
                    }
                    if let Some((k, n)) = idle {
                        c.push(k);
                        c.push(n.to_string().into_bytes());
                    }
                    if let Some(n) = retry {
                        c.push(s("RETRYCOUNT"));
                        c.push(n.to_string().into_bytes());
                    }
                    if force {
                        c.push(s("FORCE"));
                    }
                    if justid {
                        c.push(s("JUSTID"));
                    }
                }
                self.run(c, H::Custom(Custom::XClaim))
            }
            "xdel" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XDEL"), k];
                for v in a.v[1].as_array().map(|x| x.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    c.push(v.to_bytes());
                }
                self.run(c, H::Long)
            }
            "xgroup" => {
                let op = a.v[0].to_bytes();
                let mut c = vec![s("XGROUP"), op.clone()];
                let opu = op.to_ascii_uppercase();
                if opu != b"HELP" {
                    if !a.v[1].is_null() {
                        let k = self.zkey(&a.v[1]);
                        c.push(k);
                    }
                    for v in &a.v[2..4] {
                        if !v.is_null() {
                            c.push(v.to_bytes());
                        }
                    }
                    if opu == b"CREATE" && a.v[4].truthy() {
                        c.push(s("MKSTREAM"));
                    }
                    if (opu == b"CREATE" || opu == b"SETID") && a.v[5].to_long() != -2 {
                        c.push(s("ENTRIESREAD"));
                        c.push(a.v[5].to_long().to_string().into_bytes());
                    }
                }
                self.run(c, H::Variant)
            }
            "xinfo" => {
                let mut c = vec![s("XINFO"), a.v[0].to_bytes()];
                if !a.v[1].is_null() {
                    let k = self.zkey(&a.v[1]);
                    c.push(k);
                }
                if !a.v[2].is_null() {
                    c.push(a.v[2].to_bytes());
                }
                let count = a.v[3].to_long();
                if count > -1 {
                    c.push(s("COUNT"));
                    c.push(count.to_string().into_bytes());
                }
                self.run(c, H::Custom(Custom::XInfo))
            }
            "xlen" => key_cmd!("XLEN", H::Long),
            "xpending" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XPENDING"), k, a.v[1].to_bytes()];
                if !a.v[2].is_null() && !a.v[3].is_null() {
                    c.push(a.v[2].to_bytes());
                    c.push(a.v[3].to_bytes());
                    c.push(a.v[4].to_long().to_string().into_bytes());
                    if !a.v[5].is_null() {
                        c.push(a.v[5].to_bytes());
                    }
                }
                self.run(c, H::RawVariant)
            }
            "xrange" | "xrevrange" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s(&m.to_ascii_uppercase()), k, a.v[1].to_bytes(), a.v[2].to_bytes()];
                let count = a.v[3].to_long();
                if count > -1 {
                    c.push(s("COUNT"));
                    c.push(count.to_string().into_bytes());
                }
                self.run(c, H::Custom(Custom::Stream))
            }
            "xread" | "xreadgroup" => {
                let group = m == "xreadgroup";
                let off = if group { 2 } else { 0 };
                let mut c = vec![s(&m.to_ascii_uppercase())];
                if group {
                    c.push(s("GROUP"));
                    c.push(a.v[0].to_bytes());
                    c.push(a.v[1].to_bytes());
                }
                let count = a.v[off + 1].to_long();
                let block = a.v[off + 2].to_long();
                if count > -1 && !(group && a.argc <= off + 1) {
                    c.push(s("COUNT"));
                    c.push(count.to_string().into_bytes());
                }
                if block > -1 && !(group && a.argc <= off + 2) {
                    c.push(s("BLOCK"));
                    c.push(block.to_string().into_bytes());
                }
                c.push(s("STREAMS"));
                let Zval::Arr(streams) = a.v[off].clone() else { return Ok(Zval::Bool(false)) };
                for k in streams.iter().map(|(k, _)| k.to_bytes()).collect::<Vec<_>>() {
                    c.push(self.key(&k));
                }
                for v in streams.values() {
                    c.push(v.to_bytes());
                }
                self.run(c, H::Custom(Custom::StreamRead))
            }
            "xtrim" => {
                let k = self.zkey(&a.v[0]);
                let mut c = vec![s("XTRIM"), k, s(if a.v[3].truthy() { "MINID" } else { "MAXLEN" }), s(if a.v[2].truthy() { "~" } else { "=" }), a.v[1].to_bytes()];
                let limit = a.v[4].to_long();
                if limit > -1 && a.v[2].truthy() {
                    c.push(s("LIMIT"));
                    c.push(limit.to_string().into_bytes());
                }
                self.run(c, H::Long)
            }
            _ => Err(Exception { class: "Error", message: format!("Call to undefined method Redis::{name}()") }),
        }
    }

    /// the keys of a variadic key command: the values of an array first argument, or every argument
    fn varkeys(&mut self, v: &[Zval]) -> Vec<Vec<u8>> {
        match v.first() {
            Some(Zval::Arr(x)) => x.values().cloned().collect::<Vec<_>>().iter().map(|k| self.zkey(k)).collect(),
            _ => v.to_vec().iter().map(|k| self.zkey(k)).collect(),
        }
    }

    fn construct(&mut self, options: &Zval) -> Res<Zval> {
        if let Zval::Arr(o) = options {
            self.configure("Redis", o)?;
        }
        Ok(Zval::Null)
    }

    /// redis_sock_configure(): the options of `new Redis($options)` / `new RedisSentinel($options)` in
    /// their order (the keys case-insensitive); a bad value is a ValueError and stops there, an
    /// unknown key a warning. The socket is not connected.
    pub(crate) fn configure(&mut self, class: &str, o: &PhpArray) -> Res<()> {
        let value_error = |m: &str| Exception { class: "ValueError", message: m.into() };
        for (k, v) in o.iter() {
            let Key::Str(k) = k else { continue };
            let key = String::from_utf8_lossy(k).to_ascii_lowercase();
            match key.as_str() {
                "host" => {
                    let Zval::Str(h) = v else { return Err(value_error("Invalid host")) };
                    self.host = String::from_utf8_lossy(h).into_owned();
                    if !self.has_sock {
                        self.port = if self.sentinel { 26379 } else { 6379 };
                    }
                    self.has_sock = true;
                }
                "port" => {
                    let Zval::Long(p) = v else { return Err(value_error("Invalid port")) };
                    if !self.has_sock {
                        self.host = "127.0.0.1".into();
                    }
                    self.port = *p as u16;
                    self.has_sock = true;
                }
                "connecttimeout" => {
                    if !matches!(v, Zval::Long(_) | Zval::Double(_)) {
                        return Err(value_error("Invalid connect timeout"));
                    }
                    self.timeout = v.to_double();
                }
                "readtimeout" => {
                    if !matches!(v, Zval::Long(_) | Zval::Double(_)) {
                        return Err(value_error("Invalid read timeout"));
                    }
                    self.read_timeout = v.to_double();
                }
                "persistent" => {
                    if let Zval::Str(id) = v {
                        self.persistent_id = Some(String::from_utf8_lossy(id).into_owned());
                        self.persistent = true;
                    } else {
                        self.persistent = v.truthy();
                    }
                }
                "retryinterval" => {
                    if !matches!(v, Zval::Long(_) | Zval::Double(_)) {
                        return Err(value_error("Invalid retry interval"));
                    }
                    // kept as given (redis_sock_create() scales connect()'s value only)
                    self.retry_interval = v.to_long() as u64;
                }
                "ssl" => {
                    let Zval::Arr(ssl) = v else { return Err(value_error("Invalid SSL context options")) };
                    self.ssl = Some(ssl.iter().map(|(k, v)| (String::from_utf8_lossy(&k.to_bytes()).into_owned(), if matches!(v, Zval::Bool(true)) { "1".into() } else { v.to_string_lossy() })).collect());
                }
                "auth" => {
                    if !matches!(v, Zval::Str(_) | Zval::Arr(_)) {
                        return Err(value_error("Invalid auth credentials"));
                    }
                    self.auth = Some(v.clone());
                }
                "backoff" => {
                    // redis_sock_set_backoff(): base and cap in milliseconds; the keys before a bad
                    // value stay set
                    let ok = match v {
                        Zval::Arr(b) => {
                            let mut ok = true;
                            for (k, x) in b.iter() {
                                let Key::Str(k) = k else { continue };
                                let n = x.to_long();
                                match k.as_slice() {
                                    b"algorithm" if (0..crate::pool::BACKOFF_ALGORITHMS).contains(&n) => self.backoff.algorithm = n,
                                    b"base" if n >= 0 => self.backoff.base = (n as u64).wrapping_mul(1000),
                                    b"cap" if n >= 0 => self.backoff.cap = (n as u64).wrapping_mul(1000),
                                    b"algorithm" | b"base" | b"cap" => {
                                        ok = false;
                                        break;
                                    }
                                    k => self.warn(format!("{class}::__construct(): Skip unknown backoff option '{}'", String::from_utf8_lossy(k))),
                                }
                            }
                            ok
                        }
                        _ => false,
                    };
                    if !ok {
                        return Err(value_error("Invalid backoff options"));
                    }
                }
                _ => self.warn(format!("{class}::__construct(): Skip unknown option '{}'", String::from_utf8_lossy(k))),
            }
        }
        Ok(())
    }

    fn connect_method(&mut self, a: &Args, persistent: bool) -> Res<Zval> {
        let host = a.v[0].to_string_lossy();
        let mut port = a.v[1].to_long();
        if host.starts_with('/') || host.starts_with("unix://") {
            port = 0;
        } else if port == -1 || port == 0 {
            port = 6379;
        }
        if a.v[2].to_double() > i32::MAX as f64 {
            return Err(Exception { class: "ValueError", message: "Invalid connect timeout".into() });
        }
        if a.v[5].to_double() > i32::MAX as f64 {
            return Err(Exception { class: "ValueError", message: "Invalid read timeout".into() });
        }
        let retry_interval = a.v[4].to_long();
        if retry_interval < 0 || retry_interval > i32::MAX as i64 {
            return Err(Exception { class: "ValueError", message: "Invalid retry interval".into() });
        }
        // the old socket goes (a pconnect() stream back to its pool), then redis_sock_create(): a new
        // socket with the default options, the credentials only from the context
        if self.has_sock {
            self.disconnect(false, true);
        }
        self.conn = None;
        self.host = host;
        self.port = port as u16;
        self.has_sock = true;
        self.timeout = a.v[2].to_double();
        self.read_timeout = a.v[5].to_double();
        self.persistent = persistent;
        self.persistent_id = if persistent { a.v[3].is_null().then(|| None).unwrap_or_else(|| Some(a.v[3].to_string_lossy())) } else { None };
        self.status = Status::Disconnected;
        self.watching = false;
        self.dbnum = 0;
        self.auth = None;
        self.mode = ATOMIC;
        self.callbacks.clear();
        self.pipeline_buf.clear();
        self.pipeline_multi = None;
        self.last_error = None;
        self.serializer = SERIALIZER_NONE;
        self.prefix = None;
        self.scan = SCAN_NORETRY;
        self.reply_literal = false;
        self.null_mbulk_as_null = false;
        self.compression_level = 0;
        self.tcp_keepalive = 0;
        self.ssl = None;
        self.retry_interval = (retry_interval as u64) * 1000;
        self.max_retries = 10;
        self.backoff = crate::pool::Backoff::new(self.retry_interval);
        if let Zval::Arr(ctx) = &a.v[6] {
            if let Some(auth) = ctx.get_str("auth") {
                self.auth = Some(auth.clone());
            }
            if let Some(Zval::Arr(ssl)) = ctx.get_str("stream") {
                self.ssl = Some(ssl.iter().map(|(k, v)| (String::from_utf8_lossy(&k.to_bytes()).into_owned(), if matches!(v, Zval::Bool(true)) { "1".into() } else { v.to_string_lossy() })).collect());
            }
        }
        // the socket only (AUTH and SELECT come before the first command); a failure frees it
        self.freed = false;
        match self.open_socket() {
            Ok(()) => Ok(Zval::Bool(true)),
            Err(e) => {
                self.freed = true;
                self.has_sock = false;
                Err(e)
            }
        }
    }

    fn multi_method(&mut self, mode: i64) -> Res<Zval> {
        match mode {
            PIPELINE => {
                if self.mode & MULTI != 0 && self.mode & PIPELINE == 0 {
                    return Err(Exception { class: "Error", message: "Redis::multi(): Can't activate pipeline in multi mode!".into() });
                }
                self.mode |= PIPELINE;
                Ok(Zval::Object("Redis".into()))
            }
            MULTI => {
                if self.mode & PIPELINE != 0 {
                    if self.pipeline_multi.is_none() {
                        self.pipeline_buf.extend_from_slice(&command(&[b"MULTI".to_vec()]));
                        self.callbacks.push(H::MultiStart);
                        self.pipeline_multi = Some(vec![]);
                    }
                    return Ok(Zval::Object("Redis".into()));
                }
                if self.mode & MULTI != 0 {
                    return Ok(Zval::Object("Redis".into()));
                }
                self.ensure_connected()?;
                self.send(&command(&[b"MULTI".to_vec()]))?;
                let ok = matches!(self.sock_read()?, Some(r) if r.as_slice() == b"+OK");
                if !ok {
                    return Ok(Zval::Bool(false));
                }
                self.mode = MULTI;
                Ok(Zval::Object("Redis".into()))
            }
            _ => {
                self.warn("Redis::multi(): Unknown mode sent to Redis::multi");
                Ok(Zval::Bool(false))
            }
        }
    }

    fn exec_method(&mut self) -> Res<Zval> {
        if self.mode & PIPELINE != 0 {
            if let Some(hs) = self.pipeline_multi.take() {
                self.pipeline_buf.extend_from_slice(&command(&[b"EXEC".to_vec()]));
                self.callbacks.push(H::PipelineExec(hs));
                return Ok(Zval::Object("Redis".into()));
            }
            let buf = std::mem::take(&mut self.pipeline_buf);
            let hs = std::mem::take(&mut self.callbacks);
            self.mode = ATOMIC;
            let mut out = PhpArray::new();
            if buf.is_empty() {
                return Ok(Zval::Arr(out));
            }
            self.ensure_connected()?;
            self.send(&buf)?;
            for h in &hs {
                let v = self.apply(h)?;
                if !matches!(h, H::Queued | H::MultiStart) {
                    out.push(v);
                }
            }
            return Ok(Zval::Arr(out));
        }
        if self.mode & MULTI != 0 {
            self.ensure_connected()?;
            self.send(&command(&[b"EXEC".to_vec()]))?;
            let hs = std::mem::take(&mut self.callbacks);
            self.mode = ATOMIC;
            self.watching = false;
            let line = self.gets()?;
            if line.first() != Some(&b'*') {
                if line.first() == Some(&b'-') {
                    self.set_err(&line[1..]);
                    self.error_throw()?;
                }
                return Ok(Zval::Bool(false));
            }
            if atol(&line[1..]) < 0 {
                return Ok(Zval::Bool(false));
            }
            let mut out = PhpArray::new();
            for h in &hs {
                out.push(self.apply(h)?);
            }
            return Ok(Zval::Arr(out));
        }
        self.ensure_connected()?;
        Ok(Zval::Bool(false))
    }

    fn config_method(&mut self, a: &Args) -> Res<Zval> {
        let op = a.v[0].to_bytes();
        let mut c = vec![b"CONFIG".to_vec(), op.clone()];
        let opu = op.to_ascii_uppercase();
        match opu.as_slice() {
            b"GET" => {
                match &a.v[1] {
                    Zval::Arr(x) => c.extend(x.values().map(|v| v.to_bytes())),
                    Zval::Null => return Ok(Zval::Bool(false)),
                    v => c.push(v.to_bytes()),
                }
                self.run(c, H::Zipped(false, Decode::None))
            }
            b"SET" => {
                match &a.v[1] {
                    Zval::Arr(x) => {
                        for (k, v) in x.iter() {
                            c.push(k.to_bytes());
                            c.push(v.to_bytes());
                        }
                    }
                    Zval::Null => return Ok(Zval::Bool(false)),
                    v => {
                        if a.v[2].is_null() {
                            return Ok(Zval::Bool(false));
                        }
                        c.push(v.to_bytes());
                        c.push(a.v[2].to_bytes());
                    }
                }
                self.run(c, H::Bool)
            }
            b"RESETSTAT" | b"REWRITE" => self.run(c, H::Bool),
            _ => {
                self.warn(format!("Redis::config(): Unknown operation '{}'", String::from_utf8_lossy(&op)));
                Ok(Zval::Bool(false))
            }
        }
    }

    /// redis_client_cmd(): the subcommands phpredis knows, with their argument checks (an unknown
    /// subcommand or a bad argument gives false and sends nothing)
    fn client_method(&mut self, a: &Args) -> Res<Zval> {
        let op = a.v[0].to_bytes();
        let opu = op.to_ascii_uppercase();
        let rest: Vec<Zval> = a.v[1..].to_vec();
        let mut c = vec![b"CLIENT".to_vec()];
        let is_str = |v: Option<&Zval>| matches!(v, Some(Zval::Str(_)));
        let one_of = |v: &Zval, opts: &[&str]| matches!(v, Zval::Str(x) if opts.iter().any(|o| x.eq_ignore_ascii_case(o.as_bytes())));
        let on_off = |v: &Zval, on: &str, off: &str| -> Vec<u8> {
            if one_of(v, &[on, off]) { v.to_bytes() } else if v.truthy() { on.to_ascii_uppercase().into_bytes() } else { off.to_ascii_uppercase().into_bytes() }
        };
        let fail = Ok(Zval::Bool(false));
        let h = match opu.as_slice() {
            b"INFO" => {
                c.push(b"INFO".to_vec());
                H::ClientInfo
            }
            b"LIST" => {
                c.push(b"LIST".to_vec());
                match rest.first() {
                    None => {}
                    Some(Zval::Arr(o)) => {
                        if let Some(t) = o.get_str("type") {
                            if !one_of(t, &["normal", "master", "replica", "pubsub"]) {
                                return fail;
                            }
                            c.push(b"TYPE".to_vec());
                            c.push(t.to_bytes());
                        }
                        if let Some(id) = o.get_str("id") {
                            match id {
                                Zval::Str(x) => {
                                    c.push(b"ID".to_vec());
                                    c.push(x.clone());
                                }
                                Zval::Arr(ids) if !ids.is_empty() => {
                                    c.push(b"ID".to_vec());
                                    c.extend(ids.values().map(|v| v.to_bytes()));
                                }
                                _ => return fail,
                            }
                        }
                    }
                    _ => return fail,
                }
                H::ClientList
            }
            b"CACHING" => {
                let Some(v) = rest.first() else { return fail };
                c.push(b"CACHING".to_vec());
                c.push(on_off(v, "yes", "no"));
                H::Bool
            }
            b"GETNAME" => {
                c.push(b"GETNAME".to_vec());
                H::Str(false)
            }
            b"GETREDIR" | b"ID" => {
                c.push(op.clone());
                H::Long
            }
            b"KILL" => {
                c.push(b"KILL".to_vec());
                let (addr, opts) = match rest.as_slice() {
                    [] => (None, None),
                    [Zval::Str(x)] => (Some(x.clone()), None),
                    [Zval::Arr(o)] => (None, Some(o.clone())),
                    [Zval::Str(x), Zval::Arr(o), ..] => (Some(x.clone()), Some(o.clone())),
                    _ => return fail,
                };
                if let Some(x) = addr {
                    c.push(x);
                }
                if let Some(o) = opts {
                    for name in ["id", "type", "user", "addr", "laddr", "skipme"] {
                        let Some(v) = o.get_str(name) else { continue };
                        let ok = match name {
                            "type" => one_of(v, &["normal", "master", "slave", "replica", "pubsub"]),
                            "skipme" => one_of(v, &["yes", "no"]),
                            _ => matches!(v, Zval::Str(_)),
                        };
                        if !ok {
                            return fail;
                        }
                        c.push(name.to_ascii_uppercase().into_bytes());
                        c.push(v.to_bytes());
                    }
                }
                H::Bool
            }
            b"NO-EVICT" => {
                let Some(v) = rest.first() else { return fail };
                c.push(b"NO-EVICT".to_vec());
                c.push(on_off(v, "on", "off"));
                H::Bool
            }
            b"PAUSE" => {
                let Some(Zval::Long(ms)) = rest.first() else { return fail };
                c.push(b"PAUSE".to_vec());
                c.push(ms.to_string().into_bytes());
                if let Some(m) = rest.get(1) {
                    if !one_of(m, &["write", "all"]) {
                        return fail;
                    }
                    c.push(m.to_bytes());
                }
                H::Bool
            }
            b"REPLY" => {
                c.push(b"REPLY".to_vec());
                if let Some(m) = rest.first() {
                    if !one_of(m, &["on", "off", "skip"]) {
                        return fail;
                    }
                    c.push(m.to_bytes());
                }
                H::Bool
            }
            b"SETNAME" => {
                if !is_str(rest.first()) {
                    return fail;
                }
                c.push(b"SETNAME".to_vec());
                c.push(rest[0].to_bytes());
                H::Bool
            }
            b"TRACKING" => {
                let Some(v) = rest.first() else { return fail };
                c.push(b"TRACKING".to_vec());
                c.push(on_off(v, "on", "off"));
                match rest.get(1) {
                    None => {}
                    Some(Zval::Arr(o)) => {
                        if let Some(r) = o.get_str("redirect") {
                            if !matches!(r, Zval::Str(_)) {
                                return fail;
                            }
                            c.push(b"REDIRECT".to_vec());
                            c.push(r.to_bytes());
                        }
                        if let Some(p) = o.get_str("prefix") {
                            match p {
                                Zval::Arr(ps) => {
                                    for x in ps.values() {
                                        c.push(b"PREFIX".to_vec());
                                        c.push(x.to_bytes());
                                    }
                                }
                                Zval::Str(x) => {
                                    c.push(b"PREFIX".to_vec());
                                    c.push(x.clone());
                                }
                                _ => return fail,
                            }
                        }
                        for f in ["bcast", "optin", "optout", "noloop"] {
                            if o.get_str(f).is_some_and(|v| v.truthy()) {
                                c.push(f.to_ascii_uppercase().into_bytes());
                            }
                        }
                    }
                    _ => return fail,
                }
                H::Bool
            }
            b"TRACKINGINFO" => {
                c.push(b"TRACKINGINFO".to_vec());
                H::Variant
            }
            b"UNBLOCK" => {
                if !is_str(rest.first()) {
                    return fail;
                }
                c.push(b"UNBLOCK".to_vec());
                c.push(rest[0].to_bytes());
                if let Some(m) = rest.get(1) {
                    if !one_of(m, &["timeout", "error"]) {
                        return fail;
                    }
                    c.push(m.to_bytes());
                }
                H::Long
            }
            b"UNPAUSE" => {
                // phpredis 6.1 announces three arguments for the two it sends
                c.push(b"UNPAUSE".to_vec());
                return self.run_raw(raw_command(3, &c), H::Bool);
            }
            _ => return fail,
        };
        self.run(c, h)
    }

    fn set_method(&mut self, a: &Args) -> Res<Zval> {
        let k = self.zkey(&a.v[0]);
        let v = self.pack(&a.v[1].clone());
        let mut exp_type: Option<Vec<u8>> = None;
        let mut expire: Option<Zval> = None;
        let mut set_type: Option<Vec<u8>> = None;
        let (mut keep_ttl, mut get) = (false, false);
        match &a.v[2] {
            Zval::Arr(o) => {
                for (key, val) in o.iter() {
                    match (key, val) {
                        (Key::Str(kk), _) if [&b"EX"[..], b"PX", b"EXAT", b"PXAT"].iter().any(|x| kk.eq_ignore_ascii_case(x)) => {
                            exp_type = Some(kk.clone());
                            expire = Some(val.clone());
                        }
                        (_, Zval::Str(t)) if t.eq_ignore_ascii_case(b"KEEPTTL") => keep_ttl = true,
                        (_, Zval::Str(t)) if t.eq_ignore_ascii_case(b"GET") => get = true,
                        (_, Zval::Str(t)) if t.eq_ignore_ascii_case(b"NX") || t.eq_ignore_ascii_case(b"XX") => set_type = Some(t.clone()),
                        _ => {}
                    }
                }
            }
            Zval::Null => {}
            v => expire = Some(v.clone()),
        }
        let mut lexpire = 0;
        if let Some(e) = &expire {
            match expiry_long(e) {
                Some(l) if l >= 1 => lexpire = l,
                _ => {
                    self.warn(format!("Redis::set(): {} passed as EXPIRY is invalid (must be an int, float, or numeric string >= 1)", e.type_name()));
                    return Ok(Zval::Bool(false));
                }
            }
        }
        if keep_ttl && exp_type.is_some() {
            self.warn("Redis::set(): KEEPTTL can't be combined with EX or PX option");
            return Ok(Zval::Bool(false));
        }
        if exp_type.is_some() || set_type.is_some() || keep_ttl || get {
            let mut c = vec![b"SET".to_vec(), k, v];
            if let Some(t) = exp_type {
                c.push(t);
                c.push(lexpire.to_string().into_bytes());
            }
            if let Some(t) = set_type {
                c.push(t);
            }
            if keep_ttl {
                c.push(b"KEEPTTL".to_vec());
            }
            if get {
                c.push(b"GET".to_vec());
                return self.run(c, H::Str(true));
            }
            return self.run(c, H::Bool);
        }
        if expire.is_some() {
            return self.run(vec![b"SETEX".to_vec(), k, lexpire.to_string().into_bytes(), v], H::Bool);
        }
        self.run(vec![b"SET".to_vec(), k, v], H::Bool)
    }

    fn hset_method(&mut self, a: &Args) -> Res<Zval> {
        let k = self.zkey(&a.v[0]);
        let rest = a.v[1..].to_vec();
        let mut c = vec![b"HSET".to_vec(), k];
        match rest.as_slice() {
            [Zval::Arr(f)] => {
                // the header counts every field; phpredis only writes the string keys
                let n = 2 + 2 * f.len();
                for (fk, v) in f.iter() {
                    if let Key::Str(name) = fk {
                        c.push(name.clone());
                        c.push(self.pack(v));
                    }
                }
                if c.len() != n {
                    return self.run_raw(raw_command(n, &c), H::Long);
                }
            }
            r if !r.is_empty() && r.len() % 2 == 0 => {
                for pair in r.chunks(2) {
                    c.push(self.zstr(&pair[0]));
                    c.push(self.pack(&pair[1]));
                }
            }
            _ => {
                return Ok(Zval::Bool(false));
            }
        }
        self.run(c, H::Long)
    }

    /// a command already in RESP (phpredis' own malformed ones)
    fn run_raw(&mut self, bytes: Vec<u8>, h: H) -> Res<Zval> {
        if self.mode & PIPELINE != 0 {
            self.pipeline_buf.extend_from_slice(&bytes);
            self.callbacks.push(h);
            return Ok(Zval::Object("Redis".into()));
        }
        self.ensure_connected()?;
        self.send(&bytes)?;
        if self.mode & MULTI != 0 {
            let ok = matches!(self.sock_read()?, Some(r) if r.starts_with(b"+QUEUED"));
            if !ok {
                return Ok(Zval::Bool(false));
            }
            self.callbacks.push(h);
            return Ok(Zval::Object("Redis".into()));
        }
        self.apply(&h)
    }

    fn zadd_method(&mut self, a: &Args) -> Res<Zval> {
        if a.argc < 3 {
            return Err(Exception { class: "ArgumentCountError", message: format!("Redis::zAdd() expects at least 3 arguments, {} given", a.argc) });
        }
        let k = self.zkey(&a.v[0]);
        let mut c = vec![b"ZADD".to_vec(), k];
        let mut rest = a.v[1..].to_vec();
        let mut incr = false;
        if let Some(Zval::Arr(o)) = rest.first().cloned() {
            rest.remove(0);
            let mut flags: Vec<Vec<u8>> = vec![];
            for v in o.values() {
                let t = v.to_bytes();
                let up = t.to_ascii_uppercase();
                match up.as_slice() {
                    b"NX" | b"XX" | b"LT" | b"GT" | b"CH" => flags.push(up),
                    b"INCR" => {
                        incr = true;
                    }
                    _ => {}
                }
            }
            c.extend(flags);
            if incr {
                c.push(b"INCR".to_vec());
            }
        }
        if rest.is_empty() || rest.len() % 2 != 0 {
            return Ok(Zval::Bool(false));
        }
        for pair in rest.chunks(2) {
            let Some(sc) = score(&pair[0]) else {
                self.warn("Redis::zAdd(): scores must be numeric or '-inf', 'inf', '+inf'");
                return Ok(Zval::Bool(false));
            };
            c.push(sc);
            c.push(self.pack(&pair[1]));
        }
        self.run(c, if incr { H::Double } else { H::Long })
    }

    fn zrange_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let store = m == "zrangestore";
        let off = store as usize;
        let mut c = vec![if store { b"ZRANGESTORE".to_vec() } else { b"ZRANGE".to_vec() }];
        if store {
            let d = self.zkey(&a.v[0]);
            c.push(d);
        }
        let k = self.zkey(&a.v[off]);
        c.push(k);
        c.push(a.v[off + 1].to_bytes());
        c.push(a.v[off + 2].to_bytes());
        let mut withscores = false;
        match &a.v[off + 3] {
            Zval::Arr(o) => {
                // phpredis 6.1 sends neither BYSCORE / BYLEX nor REV (only LIMIT and WITHSCORES)
                for (key, v) in o.iter() {
                    let Key::Str(kk) = key else { continue };
                    if kk.eq_ignore_ascii_case(b"withscores") {
                        withscores = v.truthy();
                    } else if kk.eq_ignore_ascii_case(b"limit")
                        && let Zval::Arr(l) = v
                        && l.len() == 2
                    {
                        c.push(b"LIMIT".to_vec());
                        c.push(l.index(0).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
                        c.push(l.index(1).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
                    }
                }
            }
            v => withscores = v.truthy(),
        }
        if withscores && !store {
            c.push(b"WITHSCORES".to_vec());
        }
        let h = if store { H::Long } else if withscores { H::Zipped(true, Decode::Double) } else { H::Mbulk(true) };
        self.run(c, h)
    }

    fn scan_method(&mut self, m: &str, a: &mut Args) -> Res<Zval> {
        if self.mode != ATOMIC {
            return Err(Exception { class: "Error", message: format!("Redis::{m}(): Can't call SCAN commands in multi or pipeline mode!") });
        }
        let keyed = m != "scan";
        let it_i = keyed as usize;
        let mut c = vec![m.to_ascii_uppercase().into_bytes()];
        if keyed {
            let k = self.zkey(&a.v[0]);
            c.push(k);
        }
        // the iterator: null starts, 0 is the end; phpredis keeps cursors as unsigned 64 bit numbers
        // (sent as signed ones) and gives a cursor above PHP_INT_MAX back as a string
        let start = a.v[it_i].is_null();
        let cur: u64 = match &a.v[it_i] {
            Zval::Null => {
                a.v[it_i] = Zval::Long(0);
                0
            }
            Zval::Str(s) => strtoull(s),
            v => v.to_long() as u64,
        };
        if cur == 0 && !start {
            return Ok(Zval::Bool(false));
        }
        let pattern = a.v[it_i + 1].clone();
        let count = a.v[it_i + 2].to_long();
        let typ = if keyed { Zval::Null } else { a.v[3].clone() };
        let mut cursor = (cur as i64).to_string().into_bytes();
        loop {
            let mut cmd = c.clone();
            cmd.push(cursor.clone());
            if count > 0 {
                cmd.push(b"COUNT".to_vec());
                cmd.push(count.to_string().into_bytes());
            }
            let prefixed = !keyed && self.scan & SCAN_PREFIX != 0 && self.prefix.is_some();
            if !pattern.is_null() || prefixed {
                cmd.push(b"MATCH".to_vec());
                let p = if pattern.is_null() { vec![] } else { pattern.to_bytes() };
                cmd.push(if prefixed { self.key(&p) } else { p });
            }
            if !typ.is_null() {
                cmd.push(b"TYPE".to_vec());
                cmd.push(typ.to_bytes());
            }
            self.ensure_connected()?;
            self.send(&command(&cmd))?;
            // [cursor, [items]]
            let Some(2) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
            let Some(next) = self.sock_read()? else { return Ok(Zval::Bool(false)) };
            let Some(n) = self.mbulk_header()? else { return Ok(Zval::Bool(false)) };
            let out = match m {
                "hscan" => {
                    let items = self.mbulk_items(n, false)?;
                    let mut out = PhpArray::new();
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        let v = match v {
                            Zval::Str(b) => self.unpack(&b),
                            v => v,
                        };
                        out.set(Key::from_bytes(&k.to_bytes()), v);
                    }
                    out
                }
                "zscan" => {
                    let items = self.mbulk_items(n, false)?;
                    let mut out = PhpArray::new();
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        let k = match k {
                            Zval::Str(b) => self.unpack(&b),
                            k => k,
                        };
                        let k = self.zstr(&k);
                        out.set(Key::from_bytes(&k), Zval::Double(atof(&v.to_bytes())));
                    }
                    out
                }
                "sscan" => PhpArray::list(self.mbulk_items(n, true)?),
                _ => PhpArray::list(self.mbulk_items(n, false)?),
            };
            let next_u = strtoull(&next);
            a.v[it_i] = if next_u > i64::MAX as u64 { Zval::Str(next.clone()) } else { Zval::Long(next_u as i64) };
            cursor = (next_u as i64).to_string().into_bytes();
            if self.scan & SCAN_RETRY != 0 && out.is_empty() && next_u != 0 {
                continue;
            }
            return Ok(Zval::Arr(out));
        }
    }

    fn sort_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let k = self.zkey(&a.v[0]);
        let mut c = vec![m.to_ascii_uppercase().into_bytes(), k];
        if let Zval::Arr(o) = &a.v[1] {
            let get = |n: &str| o.iter().find(|(k, _)| matches!(k, Key::Str(k) if k.eq_ignore_ascii_case(n.as_bytes()))).map(|(_, v)| v.clone());
            if let Some(by) = get("by") {
                c.push(b"BY".to_vec());
                c.push(by.to_bytes());
            }
            if let Some(sort) = get("sort") {
                c.push(sort.to_bytes());
            }
            if let Some(g) = get("get") {
                match g {
                    Zval::Arr(gs) => {
                        for x in gs.values() {
                            c.push(b"GET".to_vec());
                            c.push(x.to_bytes());
                        }
                    }
                    x => {
                        c.push(b"GET".to_vec());
                        c.push(x.to_bytes());
                    }
                }
            }
            if get("alpha").is_some_and(|v| v.truthy()) {
                c.push(b"ALPHA".to_vec());
            }
            if let Some(Zval::Arr(l)) = get("limit")
                && l.len() == 2
            {
                c.push(b"LIMIT".to_vec());
                c.push(l.index(0).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
                c.push(l.index(1).map(|x| x.to_long()).unwrap_or(0).to_string().into_bytes());
            }
            if let Some(st) = get("store") {
                c.push(b"STORE".to_vec());
                let sk = self.zkey(&st);
                c.push(sk);
            }
        }
        self.run(c, H::Variant)
    }

    fn sort_legacy(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let k = self.zkey(&a.v[0]);
        let mut c = vec![b"SORT".to_vec(), k];
        if !a.v[1].is_null() {
            c.push(b"BY".to_vec());
            c.push(a.v[1].to_bytes());
        }
        let (off, cnt) = (a.v[3].to_long(), a.v[4].to_long());
        if off >= 0 && cnt > 0 {
            c.push(b"LIMIT".to_vec());
            c.push(off.to_string().into_bytes());
            c.push(cnt.to_string().into_bytes());
        }
        match &a.v[2] {
            Zval::Null => {}
            Zval::Arr(g) => {
                for x in g.values() {
                    c.push(b"GET".to_vec());
                    c.push(x.to_bytes());
                }
            }
            g => {
                c.push(b"GET".to_vec());
                c.push(g.to_bytes());
            }
        }
        if m.starts_with("sortdesc") {
            c.push(b"DESC".to_vec());
        }
        if m.ends_with("alpha") {
            c.push(b"ALPHA".to_vec());
        }
        if !a.v[5].is_null() {
            c.push(b"STORE".to_vec());
            let sk = self.zkey(&a.v[5]);
            c.push(sk);
        }
        self.run(c, H::Variant)
    }

    fn georadius_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let bymember = m.starts_with("georadiusbymember");
        let k = self.zkey(&a.v[0]);
        let mut c = vec![m.to_ascii_uppercase().into_bytes(), k];
        let next = if bymember {
            c.push(self.pack(&a.v[1].clone()));
            2
        } else {
            c.push(fmt_g17(a.v[1].to_double()).into_bytes());
            c.push(fmt_g17(a.v[2].to_double()).into_bytes());
            3
        };
        // GEORADIUSBYMEMBER's radius is sent as an integer by phpredis 6.1
        c.push(if bymember { a.v[next].to_long().to_string().into_bytes() } else { fmt_g17(a.v[next].to_double()).into_bytes() });
        c.push(a.v[next + 1].to_bytes());
        // the WITH* data stays as the server sends it (strings)
        self.geo_options(&a.v[next + 2], &mut c, !m.ends_with("_ro"));
        self.run(c, H::Variant)
    }

    /// the options of GEORADIUS*: WITHCOORD, WITHDIST, WITHHASH, ASC|DESC, COUNT n [ANY], STORE /
    /// STOREDIST key; true when the reply has WITH* data
    fn geo_options(&mut self, o: &Zval, c: &mut Vec<Vec<u8>>, store_ok: bool) -> bool {
        let Zval::Arr(o) = o else { return false };
        let (mut wc, mut wd, mut wh, mut any) = (false, false, false, false);
        let mut sort: Option<Vec<u8>> = None;
        let mut count: Option<i64> = None;
        let mut store: Option<(Vec<u8>, Zval)> = None;
        for (key, v) in o.iter() {
            match key {
                Key::Int(_) => {
                    let t = v.to_bytes().to_ascii_uppercase();
                    match t.as_slice() {
                        b"WITHCOORD" => wc = true,
                        b"WITHDIST" => wd = true,
                        b"WITHHASH" => wh = true,
                        b"ASC" | b"DESC" => sort = Some(t),
                        b"ANY" => any = true,
                        _ => {}
                    }
                }
                Key::Str(kk) => {
                    let up = kk.to_ascii_uppercase();
                    match up.as_slice() {
                        b"COUNT" => {
                            if let Zval::Arr(cv) = v {
                                count = cv.index(0).map(|x| x.to_long());
                                any = cv.index(1).is_some_and(|x| x.truthy());
                            } else {
                                count = Some(v.to_long());
                            }
                        }
                        b"STORE" | b"STOREDIST" if store_ok => store = Some((up, v.clone())),
                        _ => {}
                    }
                }
            }
        }
        if wc {
            c.push(b"WITHCOORD".to_vec());
        }
        if wd {
            c.push(b"WITHDIST".to_vec());
        }
        if wh {
            c.push(b"WITHHASH".to_vec());
        }
        if let Some(s) = sort {
            c.push(s);
        }
        if let Some(n) = count {
            c.push(b"COUNT".to_vec());
            c.push(n.to_string().into_bytes());
            if any {
                c.push(b"ANY".to_vec());
            }
        }
        if let Some((name, key)) = store {
            c.push(name);
            let sk = self.zkey(&key);
            c.push(sk);
        }
        wc || wd || wh
    }

    fn geosearch_method(&mut self, m: &str, a: &Args) -> Res<Zval> {
        let store = m == "geosearchstore";
        let mut c = vec![m.to_ascii_uppercase().into_bytes()];
        let off = store as usize;
        if store {
            let d = self.zkey(&a.v[0]);
            c.push(d);
        }
        let k = self.zkey(&a.v[off]);
        c.push(k);
        match &a.v[off + 1] {
            Zval::Arr(p) => {
                c.push(b"FROMLONLAT".to_vec());
                c.push(fmt_g17(p.index(0).map(|x| x.to_double()).unwrap_or(0.0)).into_bytes());
                c.push(fmt_g17(p.index(1).map(|x| x.to_double()).unwrap_or(0.0)).into_bytes());
            }
            v => {
                c.push(b"FROMMEMBER".to_vec());
                c.push(self.pack(&v.clone()));
            }
        }
        match &a.v[off + 2] {
            Zval::Arr(s) => {
                c.push(b"BYBOX".to_vec());
                c.push(fmt_g17(s.index(0).map(|x| x.to_double()).unwrap_or(0.0)).into_bytes());
                c.push(fmt_g17(s.index(1).map(|x| x.to_double()).unwrap_or(0.0)).into_bytes());
            }
            v => {
                c.push(b"BYRADIUS".to_vec());
                c.push(fmt_g17(v.to_double()).into_bytes());
            }
        }
        c.push(a.v[off + 3].to_bytes());
        let o = a.v[off + 4].clone();
        let mut with = false;
        if let Zval::Arr(o) = &o {
            let (mut wc, mut wd, mut wh, mut any) = (false, false, false, false);
            let mut sort = None;
            let mut count = None;
            for (key, v) in o.iter() {
                match key {
                    Key::Int(_) => {
                        let t = v.to_bytes().to_ascii_uppercase();
                        match t.as_slice() {
                            b"WITHCOORD" => wc = true,
                            b"WITHDIST" => wd = true,
                            b"WITHHASH" => wh = true,
                            b"ASC" | b"DESC" => sort = Some(t),
                            b"ANY" => any = true,
                            _ => {}
                        }
                    }
                    Key::Str(kk) => {
                        let up = kk.to_ascii_uppercase();
                        if up == b"COUNT" {
                            if let Zval::Arr(cv) = v {
                                count = cv.index(0).map(|x| x.to_long());
                                any = cv.index(1).is_some_and(|x| x.truthy());
                            } else {
                                count = Some(v.to_long());
                            }
                        }
                    }
                }
            }
            if !store {
                if wc {
                    c.push(b"WITHCOORD".to_vec());
                }
                if wd {
                    c.push(b"WITHDIST".to_vec());
                }
                if wh {
                    c.push(b"WITHHASH".to_vec());
                }
            }
            if let Some(s) = sort {
                c.push(s);
            }
            if let Some(n) = count {
                c.push(b"COUNT".to_vec());
                c.push(n.to_string().into_bytes());
                if any {
                    c.push(b"ANY".to_vec());
                }
            }
            // (phpredis 6.1 does not send STOREDIST)
            with = !store && (wc || wd || wh);
        }
        let h = if store { H::Long } else if with { H::Custom(Custom::GeoSearch) } else { H::Mbulk(false) };
        self.run(c, h)
    }

    // ---- options ----

    /// getOption($option)
    pub fn get_option_zval(&self, option: i64) -> Zval {
        match option {
            OPT_SERIALIZER => Zval::Long(self.serializer),
            OPT_PREFIX => self.prefix.as_ref().map(|p| Zval::Str(p.clone())).unwrap_or(Zval::Null),
            OPT_READ_TIMEOUT => Zval::Double(self.read_timeout),
            OPT_SCAN => Zval::Long(self.scan),
            OPT_TCP_KEEPALIVE => Zval::Long(self.tcp_keepalive),
            OPT_COMPRESSION => Zval::Long(0),
            OPT_REPLY_LITERAL => Zval::Long(self.reply_literal as i64),
            OPT_COMPRESSION_LEVEL => Zval::Long(self.compression_level),
            OPT_NULL_MULTIBULK_AS_NULL => Zval::Long(self.null_mbulk_as_null as i64),
            OPT_MAX_RETRIES => Zval::Long(self.max_retries),
            OPT_BACKOFF_ALGORITHM => Zval::Long(self.backoff.algorithm),
            OPT_BACKOFF_BASE => Zval::Long((self.backoff.base / 1000) as i64),
            OPT_BACKOFF_CAP => Zval::Long((self.backoff.cap / 1000) as i64),
            _ => Zval::Bool(false),
        }
    }

    /// setOption($option, $value)
    pub fn set_option_zval(&mut self, option: i64, v: &Zval) -> bool {
        match option {
            OPT_SERIALIZER => {
                let s = v.to_long();
                if matches!(s, SERIALIZER_NONE | SERIALIZER_PHP | SERIALIZER_IGBINARY | SERIALIZER_JSON) {
                    self.serializer = s;
                    true
                } else {
                    false
                }
            }
            OPT_PREFIX => {
                let p = v.to_bytes();
                self.prefix = (!p.is_empty()).then_some(p);
                true
            }
            OPT_READ_TIMEOUT => {
                self.read_timeout = v.to_double();
                if let Some(c) = &self.conn {
                    let t = (self.read_timeout > 0.0).then(|| std::time::Duration::from_secs_f64(self.read_timeout));
                    c.get_ref().set_read_timeout(t);
                }
                true
            }
            OPT_SCAN => match v.to_long() {
                // a bit mask: NORETRY and NOPREFIX clear the bits of RETRY and PREFIX
                SCAN_NORETRY => {
                    self.scan &= !SCAN_RETRY;
                    true
                }
                SCAN_NOPREFIX => {
                    self.scan &= !SCAN_PREFIX;
                    true
                }
                b @ (SCAN_RETRY | SCAN_PREFIX) => {
                    self.scan |= b;
                    true
                }
                _ => false,
            },
            OPT_TCP_KEEPALIVE => {
                let k = v.to_long();
                if let Some(c) = &self.conn
                    && !matches!(c.get_ref(), Stream::Tcp(_) | Stream::Tls(_))
                {
                    return false;
                }
                self.tcp_keepalive = k;
                true
            }
            OPT_COMPRESSION => v.to_long() == 0,
            OPT_REPLY_LITERAL => {
                self.reply_literal = v.truthy();
                true
            }
            OPT_COMPRESSION_LEVEL => {
                self.compression_level = v.to_long();
                true
            }
            OPT_NULL_MULTIBULK_AS_NULL => {
                self.null_mbulk_as_null = v.truthy();
                true
            }
            // redis_setoption_handler(): base and cap in milliseconds, kept in microseconds
            OPT_MAX_RETRIES | OPT_BACKOFF_BASE | OPT_BACKOFF_CAP => {
                let n = v.to_long();
                if n < 0 {
                    return false;
                }
                match option {
                    OPT_MAX_RETRIES => self.max_retries = n,
                    OPT_BACKOFF_BASE => self.backoff.base = (n as u64).wrapping_mul(1000),
                    _ => self.backoff.cap = (n as u64).wrapping_mul(1000),
                }
                true
            }
            OPT_BACKOFF_ALGORITHM => {
                let b = v.to_long();
                if (0..crate::pool::BACKOFF_ALGORITHMS).contains(&b) {
                    self.backoff.algorithm = b;
                    true
                } else {
                    false
                }
            }
            o => {
                self.warn(format!("Redis::setOption(): Unknown option '{o}'"));
                false
            }
        }
    }
}

/// the arguments of a call after the coercion: `v` filled up with the defaults, `argc` the number passed
pub(crate) struct Args {
    pub v: Vec<Zval>,
    pub argc: usize,
}

/// strtoull(): the leading decimal digits as an unsigned number (saturating)
fn strtoull(s: &[u8]) -> u64 {
    let t = s.iter().position(|c| !c.is_ascii_whitespace()).map(|i| &s[i..]).unwrap_or_default();
    let (neg, t) = match t.first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut n: u64 = 0;
    for c in t.iter().take_while(|c| c.is_ascii_digit()) {
        n = match n.checked_mul(10).and_then(|n| n.checked_add((c - b'0') as u64)) {
            Some(n) => n,
            None => return u64::MAX,
        };
    }
    if neg { n.wrapping_neg() } else { n }
}

/// redis_try_get_expiry(): an int, a float or a numeric string as an integer
fn expiry_long(v: &Zval) -> Option<i64> {
    match v {
        Zval::Long(l) => Some(*l),
        Zval::Double(f) => Some(crate::zval::double_to_long(*f)),
        Zval::Str(s) => match numeric_string(s)? {
            Number::Long(l) => Some(l),
            Number::Double(f) => Some(crate::zval::double_to_long(f)),
        },
        _ => None,
    }
}

/// a command in RESP with the given argument count in its header
fn raw_command(n: usize, args: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = format!("*{n}\r\n").into_bytes();
    for x in args {
        bytes.extend_from_slice(format!("${}\r\n", x.len()).as_bytes());
        bytes.extend_from_slice(x);
        bytes.extend_from_slice(b"\r\n");
    }
    bytes
}

/// a blocking timeout: a float as %.17g, anything else as its string
fn timeout_arg(v: &Zval) -> Vec<u8> {
    match v {
        Zval::Double(f) => fmt_g17(*f).into_bytes(),
        v => v.to_bytes(),
    }
}

/// a ZADD score: an int or float as %.17g, a numeric or "-inf" / "inf" / "+inf" string as given;
/// None for anything else
fn score(v: &Zval) -> Option<Vec<u8>> {
    match v {
        Zval::Long(l) => Some(l.to_string().into_bytes()),
        Zval::Double(f) => Some(fmt_g17(*f).into_bytes()),
        Zval::Str(s) if numeric_string(s).is_some() || matches!(s.to_ascii_lowercase().as_slice(), b"-inf" | b"+inf" | b"inf") => Some(s.clone()),
        _ => None,
    }
}

/// a WEIGHTS item: numbers as %.17g, "inf" strings as given
fn weight(v: &Zval) -> Vec<u8> {
    match v {
        Zval::Str(s) if matches!(s.to_ascii_lowercase().as_slice(), b"-inf" | b"+inf" | b"inf") => s.clone(),
        Zval::Long(l) => l.to_string().into_bytes(),
        v => fmt_g17(v.to_double()).into_bytes(),
    }
}

/// redis_parse_info_response(): "key:value" lines (numbers as int or float), sections skipped
pub(crate) fn parse_info(r: &[u8]) -> PhpArray {
    let mut out = PhpArray::new();
    for line in r.split(|c| *c == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        match line.iter().position(|c| *c == b':') {
            Some(i) => {
                let (k, v) = (&line[..i], &line[i + 1..]);
                out.set_str(k, info_value(v));
            }
            None => out.push(Zval::str(line)),
        }
    }
    out
}

fn info_value(v: &[u8]) -> Zval {
    match numeric_string(v) {
        Some(Number::Long(l)) if !v.starts_with(b" ") => Zval::Long(l),
        Some(Number::Double(f)) if !v.starts_with(b" ") => Zval::Double(f),
        _ => Zval::str(v),
    }
}

/// a CLIENT LIST line: "k=v k=v" with numeric values as int
fn parse_client_line(line: &[u8]) -> PhpArray {
    let mut out = PhpArray::new();
    for part in line.split(|c| *c == b' ').filter(|p| !p.is_empty()) {
        match part.iter().position(|c| *c == b'=') {
            Some(i) => {
                let (k, v) = (&part[..i], &part[i + 1..]);
                let val = match numeric_string(v) {
                    Some(Number::Long(l)) => Zval::Long(l),
                    _ => Zval::str(v),
                };
                out.set_str(k, val);
            }
            None => out.push(Zval::str(part)),
        }
    }
    out
}

/// the WITH* items of a GEORADIUS / GEOSEARCH reply: distances and coordinates as floats
fn geo_convert(a: PhpArray) -> PhpArray {
    // member => [distance, hash, [longitude, latitude]] with the numbers as floats
    let mut out = PhpArray::new();
    for item in a.into_values() {
        if let Zval::Arr(x) = item {
            let mut it = x.into_values();
            let Some(name) = it.next() else { continue };
            let rest = it.map(|v| match v {
                Zval::Str(s) => Zval::Double(atof(&s)),
                Zval::Arr(c) => Zval::Arr(PhpArray::list(c.into_values().map(|p| Zval::Double(atof(&p.to_bytes()))))),
                v => v,
            });
            out.set(Key::from_bytes(&name.to_bytes()), Zval::Arr(PhpArray::list(rest)));
        }
    }
    out
}

/// the map-like replies (ACL GETUSER, FUNCTION LIST, XINFO …): arrays of name, value pairs as
/// name => value, recursively
fn map_convert(a: PhpArray) -> Zval {
    let items: Vec<Zval> = a.into_values().collect();
    let is_map = items.len() % 2 == 0 && items.iter().step_by(2).all(|k| matches!(k, Zval::Str(_)));
    if !is_map {
        return Zval::Arr(PhpArray::list(items.into_iter().map(|v| match v {
            Zval::Arr(x) => map_convert(x),
            v => v,
        })));
    }
    let mut out = PhpArray::new();
    let mut it = items.into_iter();
    while let (Some(k), Some(v)) = (it.next(), it.next()) {
        let v = match v {
            Zval::Arr(x) => map_convert(x),
            v => v,
        };
        out.set(Key::from_bytes(&k.to_bytes()), v);
    }
    Zval::Arr(out)
}

