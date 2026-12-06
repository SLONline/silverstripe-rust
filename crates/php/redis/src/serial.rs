//! The serializers of phpredis' OPT_SERIALIZER over [`Zval`]: PHP's serialize()/unserialize() (scalars
//! and arrays), igbinary (through the serialize() form, crate php-igbinary) and json_encode()/
//! json_decode(…, true) with the flags phpredis passes (none).

use crate::zval::{php_double, Key, PhpArray, Zval};

/// serialize()
pub fn php_serialize(v: &Zval) -> Vec<u8> {
    let mut out = vec![];
    ser(v, &mut out);
    out
}

fn ser(v: &Zval, out: &mut Vec<u8>) {
    match v {
        Zval::Null => out.extend_from_slice(b"N;"),
        Zval::Bool(b) => out.extend_from_slice(if *b { b"b:1;" } else { b"b:0;" }),
        Zval::Long(i) => out.extend_from_slice(format!("i:{i};").as_bytes()),
        Zval::Double(f) => out.extend_from_slice(format!("d:{};", php_double(*f)).as_bytes()),
        Zval::Str(s) => {
            out.extend_from_slice(format!("s:{}:\"", s.len()).as_bytes());
            out.extend_from_slice(s);
            out.extend_from_slice(b"\";");
        }
        Zval::Arr(a) => {
            out.extend_from_slice(format!("a:{}:{{", a.len()).as_bytes());
            for (k, v) in a.iter() {
                match k {
                    Key::Int(i) => out.extend_from_slice(format!("i:{i};").as_bytes()),
                    Key::Str(s) => ser(&Zval::Str(s.clone()), out),
                }
                ser(v, out);
            }
            out.push(b'}');
        }
        Zval::Object(c) => out.extend_from_slice(format!("O:{}:\"{c}\":0:{{}}", c.len()).as_bytes()),
    }
}

/// unserialize(): None where PHP fails (or the value has objects or references, which this port does
/// not represent)
pub fn php_unserialize(s: &[u8]) -> Option<Zval> {
    let mut p = 0;
    let v = unser(s, &mut p, 0)?;
    // PHP ignores trailing data after a complete value
    Some(v)
}

fn expect(s: &[u8], p: &mut usize, c: u8) -> Option<()> {
    (s.get(*p) == Some(&c)).then(|| *p += 1)
}

fn until(s: &[u8], p: &mut usize, end: u8) -> Option<Vec<u8>> {
    let start = *p;
    while *p < s.len() && s[*p] != end {
        *p += 1;
    }
    if *p >= s.len() {
        return None;
    }
    let out = s[start..*p].to_vec();
    *p += 1;
    Some(out)
}

fn int_text(t: &[u8]) -> Option<i64> {
    let digits = t.strip_prefix(b"-").or_else(|| t.strip_prefix(b"+")).unwrap_or(t);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(t).ok()?.trim_start_matches('+').parse().ok()
}

fn unser(s: &[u8], p: &mut usize, depth: usize) -> Option<Zval> {
    if depth > 4096 {
        return None;
    }
    let t = *s.get(*p)?;
    *p += 1;
    match t {
        b'N' => {
            expect(s, p, b';')?;
            Some(Zval::Null)
        }
        b'b' => {
            expect(s, p, b':')?;
            let v = until(s, p, b';')?;
            match v.as_slice() {
                b"0" => Some(Zval::Bool(false)),
                b"1" => Some(Zval::Bool(true)),
                _ => None,
            }
        }
        b'i' => {
            expect(s, p, b':')?;
            let v = until(s, p, b';')?;
            Some(Zval::Long(int_text(&v)?))
        }
        b'd' => {
            expect(s, p, b':')?;
            let v = until(s, p, b';')?;
            let f = match v.as_slice() {
                b"INF" => f64::INFINITY,
                b"-INF" => f64::NEG_INFINITY,
                b"NAN" => f64::NAN,
                _ => std::str::from_utf8(&v).ok()?.parse().ok()?,
            };
            Some(Zval::Double(f))
        }
        b's' => {
            expect(s, p, b':')?;
            let n: usize = std::str::from_utf8(&until(s, p, b':')?).ok()?.parse().ok()?;
            expect(s, p, b'"')?;
            let v = s.get(*p..*p + n)?.to_vec();
            *p += n;
            expect(s, p, b'"')?;
            expect(s, p, b';')?;
            Some(Zval::Str(v))
        }
        b'a' => {
            expect(s, p, b':')?;
            let n: usize = std::str::from_utf8(&until(s, p, b':')?).ok()?.parse().ok()?;
            expect(s, p, b'{')?;
            let mut a = PhpArray::new();
            for _ in 0..n {
                let k = match unser(s, p, depth + 1)? {
                    Zval::Long(i) => Key::Int(i),
                    Zval::Str(k) => Key::from_bytes(&k),
                    _ => return None,
                };
                let v = unser(s, p, depth + 1)?;
                a.set(k, v);
            }
            expect(s, p, b'}')?;
            Some(Zval::Arr(a))
        }
        _ => None,
    }
}

/// igbinary_serialize()
pub fn igbinary_serialize(v: &Zval) -> Vec<u8> {
    php_igbinary::igbinary_serialize(&php_serialize(v)).unwrap_or_default()
}

/// igbinary_unserialize(); None where it fails
pub fn igbinary_unserialize(s: &[u8]) -> Option<Zval> {
    let serialized = php_igbinary::igbinary_unserialize(s).ok()?;
    php_unserialize(&serialized)
}

/// json_encode($v) with no flags; None where it fails (invalid UTF-8, INF or NAN)
pub fn json_encode(v: &Zval) -> Option<Vec<u8>> {
    let mut out = vec![];
    json_enc(v, &mut out)?;
    Some(out)
}

fn json_str(s: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let text = std::str::from_utf8(s).ok()?;
    out.push(b'"');
    for c in text.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '/' => out.extend_from_slice(b"\\/"),
            '\u{8}' => out.extend_from_slice(b"\\b"),
            '\u{c}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.extend_from_slice(format!("\\u{u:04x}").as_bytes());
                }
            }
            c => out.push(c as u8),
        }
    }
    out.push(b'"');
    Some(())
}

fn json_enc(v: &Zval, out: &mut Vec<u8>) -> Option<()> {
    match v {
        Zval::Null => out.extend_from_slice(b"null"),
        Zval::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Zval::Long(i) => out.extend_from_slice(i.to_string().as_bytes()),
        Zval::Double(f) => {
            if !f.is_finite() {
                return None;
            }
            out.extend_from_slice(php_double(*f).replace('E', "e").as_bytes());
        }
        Zval::Str(s) => json_str(s, out)?,
        Zval::Arr(a) => {
            let is_list = a.iter().enumerate().all(|(i, (k, _))| *k == Key::Int(i as i64));
            if is_list {
                out.push(b'[');
                for (i, v) in a.values().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    json_enc(v, out)?;
                }
                out.push(b']');
            } else {
                out.push(b'{');
                for (i, (k, v)) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    json_str(&k.to_bytes(), out)?;
                    out.push(b':');
                    json_enc(v, out)?;
                }
                out.push(b'}');
            }
        }
        Zval::Object(_) => out.extend_from_slice(b"{}"),
    }
    Some(())
}

/// json_decode($s, true); None where it fails
pub fn json_decode(s: &[u8]) -> Option<Zval> {
    let mut p = Json { s, p: 0 };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    (p.p == s.len()).then_some(v)
}

struct Json<'a> {
    s: &'a [u8],
    p: usize,
}

impl Json<'_> {
    fn ws(&mut self) {
        while self.p < self.s.len() && matches!(self.s[self.p], b' ' | b'\t' | b'\n' | b'\r') {
            self.p += 1;
        }
    }

    fn lit(&mut self, w: &[u8]) -> bool {
        if self.s[self.p..].starts_with(w) {
            self.p += w.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Option<Zval> {
        if depth > 512 {
            return None;
        }
        match *self.s.get(self.p)? {
            b'n' if self.lit(b"null") => Some(Zval::Null),
            b't' if self.lit(b"true") => Some(Zval::Bool(true)),
            b'f' if self.lit(b"false") => Some(Zval::Bool(false)),
            b'"' => Some(Zval::Str(self.string()?)),
            b'[' => {
                self.p += 1;
                let mut a = PhpArray::new();
                self.ws();
                if self.s.get(self.p) == Some(&b']') {
                    self.p += 1;
                    return Some(Zval::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match *self.s.get(self.p)? {
                        b',' => self.p += 1,
                        b']' => {
                            self.p += 1;
                            return Some(Zval::Arr(a));
                        }
                        _ => return None,
                    }
                }
            }
            b'{' => {
                self.p += 1;
                let mut a = PhpArray::new();
                self.ws();
                if self.s.get(self.p) == Some(&b'}') {
                    self.p += 1;
                    return Some(Zval::Arr(a));
                }
                loop {
                    self.ws();
                    if self.s.get(self.p) != Some(&b'"') {
                        return None;
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.s.get(self.p) != Some(&b':') {
                        return None;
                    }
                    self.p += 1;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    a.set_str(&k, v);
                    self.ws();
                    match *self.s.get(self.p)? {
                        b',' => self.p += 1,
                        b'}' => {
                            self.p += 1;
                            return Some(Zval::Arr(a));
                        }
                        _ => return None,
                    }
                }
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<Zval> {
        let start = self.p;
        if self.s[self.p] == b'-' {
            self.p += 1;
        }
        let digits = self.p;
        while self.p < self.s.len() && self.s[self.p].is_ascii_digit() {
            self.p += 1;
        }
        let int_len = self.p - digits;
        if int_len == 0 || (int_len > 1 && self.s[digits] == b'0') {
            return None;
        }
        let mut float = false;
        if self.s.get(self.p) == Some(&b'.') {
            self.p += 1;
            let f = self.p;
            while self.p < self.s.len() && self.s[self.p].is_ascii_digit() {
                self.p += 1;
            }
            if self.p == f {
                return None;
            }
            float = true;
        }
        if matches!(self.s.get(self.p), Some(b'e' | b'E')) {
            self.p += 1;
            if matches!(self.s.get(self.p), Some(b'+' | b'-')) {
                self.p += 1;
            }
            let e = self.p;
            while self.p < self.s.len() && self.s[self.p].is_ascii_digit() {
                self.p += 1;
            }
            if self.p == e {
                return None;
            }
            float = true;
        }
        let text = std::str::from_utf8(&self.s[start..self.p]).ok()?;
        if !float {
            if let Ok(i) = text.parse::<i64>() {
                return Some(Zval::Long(i));
            }
        }
        Some(Zval::Double(text.parse().ok()?))
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.p..self.p + 4)?).ok()?;
        self.p += 4;
        u32::from_str_radix(h, 16).ok()
    }

    fn string(&mut self) -> Option<Vec<u8>> {
        self.p += 1;
        let mut out = vec![];
        loop {
            let c = *self.s.get(self.p)?;
            self.p += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.s.get(self.p)?;
                    self.p += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xd800..0xdc00).contains(&u) && self.s[self.p..].starts_with(b"\\u") {
                                let save = self.p;
                                self.p += 2;
                                let lo = self.hex4()?;
                                if (0xdc00..0xe000).contains(&lo) {
                                    u = 0x10000 + ((u - 0xd800) << 10) + (lo - 0xdc00);
                                } else {
                                    self.p = save;
                                }
                            }
                            let ch = char::from_u32(u)?;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return None,
                    }
                }
                c if c < 0x20 => return None,
                c => out.push(c),
            }
        }
        std::str::from_utf8(&out).ok()?;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut a = PhpArray::new();
        a.set_str(b"a", Zval::Long(1));
        a.set_str(b"b", Zval::Arr(PhpArray::list([Zval::Bool(true), Zval::Null, Zval::Double(1.5)])));
        let v = Zval::Arr(a);
        let s = php_serialize(&v);
        assert_eq!(s, b"a:2:{s:1:\"a\";i:1;s:1:\"b\";a:3:{i:0;b:1;i:1;N;i:2;d:1.5;}}");
        assert_eq!(php_unserialize(&s), Some(v.clone()));
        assert_eq!(json_encode(&v).unwrap(), b"{\"a\":1,\"b\":[true,null,1.5]}");
        assert_eq!(json_decode(b"{\"a\":1,\"b\":[true,null,1.5]}"), Some(v));
        assert_eq!(json_encode(&Zval::str("x/\u{e9}")).unwrap(), b"\"x\\/\\u00e9\"");
        assert_eq!(json_encode(&Zval::Double(1.0)).unwrap(), b"1");
    }
}
