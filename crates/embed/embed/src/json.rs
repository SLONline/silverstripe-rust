//! json_decode($json, true): PHP arrays keep the key order of the JSON objects, which decides
//! what array_shift() and the detectors' loops see first

/// A value of `json_decode($json, true)`.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`.
    Null,
    /// A bool.
    Bool(bool),
    /// An int.
    Int(i64),
    /// A float.
    Float(f64),
    /// A string.
    Str(String),
    /// a JSON array (a PHP list)
    List(Vec<Json>),
    /// a JSON object (a PHP array with string keys, in order)
    Map(Vec<(String, Json)>),
}

impl Json {
    /// `$array[$key]` of a map (the last duplicate wins, as in PHP)
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Map(m) => m.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            Json::List(l) => l.get(key.parse::<usize>().ok()?),
            _ => None,
        }
    }

    /// Whether the value is `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// The string, if the value is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    /// is_array()
    pub fn is_array(&self) -> bool {
        matches!(self, Json::List(_) | Json::Map(_))
    }

    /// array_is_list(): a JSON array, or an empty one
    pub fn is_list(&self) -> bool {
        match self {
            Json::List(_) => true,
            Json::Map(m) => m.is_empty(),
            _ => false,
        }
    }

    /// `=== []`
    pub fn is_empty_array(&self) -> bool {
        match self {
            Json::List(l) => l.is_empty(),
            Json::Map(m) => m.is_empty(),
            _ => false,
        }
    }

    /// the values of an array
    pub fn values(&self) -> Vec<Json> {
        match self {
            Json::List(l) => l.clone(),
            Json::Map(m) => m.iter().map(|(_, v)| v.clone()).collect(),
            _ => vec![],
        }
    }
}

/// json_decode($json, true): None when the text is not JSON
pub fn decode(text: &str) -> Option<Json> {
    let mut p = Parser { b: text.as_bytes(), i: 0, depth: 0 };
    p.ws();
    let v = p.value()?;
    p.ws();
    (p.i == p.b.len()).then_some(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn lit(&mut self, s: &str) -> bool {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<Json> {
        // json_decode()'s default depth is 512
        if self.depth > 512 {
            return None;
        }
        match *self.b.get(self.i)? {
            b'n' => self.lit("null").then_some(Json::Null),
            b't' => self.lit("true").then_some(Json::Bool(true)),
            b'f' => self.lit("false").then_some(Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.i += 1;
                self.depth += 1;
                let mut items = vec![];
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(Json::List(items));
                }
                loop {
                    self.ws();
                    items.push(self.value()?);
                    self.ws();
                    match self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                self.depth -= 1;
                Some(Json::List(items))
            }
            b'{' => {
                self.i += 1;
                self.depth += 1;
                let mut items: Vec<(String, Json)> = vec![];
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    self.depth -= 1;
                    return Some(Json::Map(items));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return None;
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value()?;
                    // a repeated key overwrites in place
                    match items.iter_mut().find(|(x, _)| *x == k) {
                        Some(e) => e.1 = v,
                        None => items.push((k, v)),
                    }
                    self.ws();
                    match self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            break;
                        }
                        _ => return None,
                    }
                }
                self.depth -= 1;
                Some(Json::Map(items))
            }
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Option<Json> {
        let s = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        let digits = |p: &mut Self| {
            let st = p.i;
            while p.i < p.b.len() && p.b[p.i].is_ascii_digit() {
                p.i += 1;
            }
            p.i > st
        };
        if !digits(self) {
            return None;
        }
        let mut float = false;
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            float = true;
            if !digits(self) {
                return None;
            }
        }
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            float = true;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !digits(self) {
                return None;
            }
        }
        let t = std::str::from_utf8(&self.b[s..self.i]).ok()?;
        if !float {
            if let Ok(i) = t.parse::<i64>() {
                return Some(Json::Int(i));
            }
        }
        t.parse::<f64>().ok().map(Json::Float)
    }

    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out: Vec<u8> = vec![];
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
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
                            let hex = |p: &mut Self| -> Option<u32> {
                                let h = std::str::from_utf8(p.b.get(p.i..p.i + 4)?).ok()?;
                                p.i += 4;
                                u32::from_str_radix(h, 16).ok()
                            };
                            let mut cp = hex(self)?;
                            if (0xD800..0xDC00).contains(&cp) {
                                if self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                    self.i += 2;
                                    let lo = hex(self)?;
                                    if !(0xDC00..0xE000).contains(&lo) {
                                        return None;
                                    }
                                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                } else {
                                    return None;
                                }
                            } else if (0xDC00..0xE000).contains(&cp) {
                                return None;
                            }
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(char::from_u32(cp)?.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return None,
                    }
                }
                c if c < 0x20 => return None,
                c => out.push(c),
            }
        }
        String::from_utf8(out).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_in_order() {
        let j = decode(r#" {"b": 1, "a": [true, null, 1.5, "xé"], "b": 2} "#).unwrap();
        assert_eq!(j, Json::Map(vec![("b".into(), Json::Int(2)), ("a".into(), Json::List(vec![Json::Bool(true), Json::Null, Json::Float(1.5), Json::Str("xé".into())]))]));
        assert!(decode("{x}").is_none());
        assert!(decode("").is_none());
    }
}
