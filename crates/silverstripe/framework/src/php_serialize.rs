//! PHP serialize()/unserialize() (and the `php` session serialize_handler) so sessions can be
//! shared with the PHP application.

/// A PHP array key.
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    /// An integer key.
    Int(i64),
    /// A string key.
    Str(String),
}

/// A PHP value as `serialize()` / `unserialize()` see it.
#[derive(Clone, Debug, PartialEq)]
pub enum PhpValue {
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
    /// An array: ordered (key, value) entries.
    Array(Vec<(Key, PhpValue)>),
    /// Objects are kept verbatim (class name, raw serialized properties `{...}` body)
    Object(String, String),
}

impl PhpValue {
    /// A `PhpValue::Str` from anything convertible to a `String`.
    pub fn str(s: impl Into<String>) -> PhpValue {
        PhpValue::Str(s.into())
    }

    /// The string of a `Str`, else None.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            PhpValue::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The int of an `Int`, or of a `Str` that parses as one; else None.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            PhpValue::Int(i) => Some(*i),
            PhpValue::Str(s) => s.parse().ok(),
            _ => None,
        }
    }

    /// `$arr[$key]` of an array (None for a missing key or a non-array).
    pub fn get(&self, key: &str) -> Option<&PhpValue> {
        match self {
            PhpValue::Array(a) => a.iter().find(|(k, _)| key_eq(k, key)).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Mutable `$arr[$key]` of an array (None for a missing key or a non-array).
    pub fn get_mut(&mut self, key: &str) -> Option<&mut PhpValue> {
        match self {
            PhpValue::Array(a) => a.iter_mut().find(|(k, _)| key_eq(k, key)).map(|(_, v)| v),
            _ => None,
        }
    }

    /// `$arr[$key] = $v` (keeps position when the key exists)
    pub fn set(&mut self, key: &str, v: PhpValue) {
        if !matches!(self, PhpValue::Array(_)) {
            *self = PhpValue::Array(vec![]);
        }
        if let PhpValue::Array(a) = self {
            match a.iter_mut().find(|(k, _)| key_eq(k, key)) {
                Some(e) => e.1 = v,
                None => a.push((php_key(key), v)),
            }
        }
    }

    /// `unset($arr[$key])`: removes the entry and returns its value.
    pub fn remove(&mut self, key: &str) -> Option<PhpValue> {
        if let PhpValue::Array(a) = self {
            if let Some(i) = a.iter().position(|(k, _)| key_eq(k, key)) {
                return Some(a.remove(i).1);
            }
        }
        None
    }

    /// serialize() into a Rust string (binary PHP strings stay mapped, see `php_bytes_to_string`)
    pub fn serialize(&self, out: &mut String) {
        let mut b = vec![];
        self.serialize_bytes(&mut b);
        out.push_str(&php_bytes_to_string(&b));
    }

    /// serialize() as PHP writes it: byte strings with their byte length
    pub fn serialize_bytes(&self, out: &mut Vec<u8>) {
        fn string(out: &mut Vec<u8>, s: &str) {
            let b = php_string_to_bytes(s);
            out.extend_from_slice(format!("s:{}:\"", b.len()).as_bytes());
            out.extend_from_slice(&b);
            out.extend_from_slice(b"\";");
        }
        match self {
            PhpValue::Null => out.extend_from_slice(b"N;"),
            PhpValue::Bool(b) => out.extend_from_slice(if *b { b"b:1;" } else { b"b:0;" }),
            PhpValue::Int(i) => out.extend_from_slice(format!("i:{i};").as_bytes()),
            PhpValue::Float(f) => out.extend_from_slice(format!("d:{f};").as_bytes()),
            PhpValue::Str(s) => string(out, s),
            PhpValue::Array(a) => {
                out.extend_from_slice(format!("a:{}:{{", a.len()).as_bytes());
                for (k, v) in a {
                    match k {
                        Key::Int(i) => out.extend_from_slice(format!("i:{i};").as_bytes()),
                        Key::Str(s) => string(out, s),
                    }
                    v.serialize_bytes(out);
                }
                out.push(b'}');
            }
            PhpValue::Object(class, body) => {
                out.extend_from_slice(format!("O:{}:\"{class}\":", class.len()).as_bytes());
                out.extend_from_slice(&php_string_to_bytes(body));
            }
        }
    }

    /// `serialize()`.
    pub fn to_serialized(&self) -> String {
        let mut s = String::new();
        self.serialize(&mut s);
        s
    }
}

fn key_eq(k: &Key, key: &str) -> bool {
    match k {
        Key::Str(s) => s == key,
        Key::Int(i) => i.to_string() == key,
    }
}

/// PHP array key normalisation: canonical integer strings become int keys
pub(crate) fn php_key(key: &str) -> Key {
    match key.parse::<i64>() {
        Ok(i) if i.to_string() == key => Key::Int(i),
        _ => Key::Str(key.to_string()),
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn expect(&mut self, c: u8) -> Option<()> {
        (self.b.get(self.i) == Some(&c)).then(|| self.i += 1)
    }

    fn until(&mut self, c: u8) -> Option<&str> {
        let start = self.i;
        let len = self.b[start..].iter().position(|&x| x == c)?;
        self.i += len + 1;
        std::str::from_utf8(&self.b[start..start + len]).ok()
    }

    fn string_body(&mut self) -> Option<String> {
        let len: usize = self.until(b':')?.parse().ok()?;
        self.expect(b'"')?;
        let s = php_bytes_to_string(self.b.get(self.i..self.i + len)?);
        self.i += len;
        self.expect(b'"')?;
        Some(s)
    }

    fn value(&mut self) -> Option<PhpValue> {
        let t = *self.b.get(self.i)?;
        self.i += 1;
        if t == b'N' {
            self.expect(b';')?;
            return Some(PhpValue::Null);
        }
        self.expect(b':')?;
        Some(match t {
            b'b' => PhpValue::Bool(self.until(b';')? == "1"),
            b'i' => PhpValue::Int(self.until(b';')?.parse().ok()?),
            b'd' => PhpValue::Float(self.until(b';')?.parse().ok()?),
            b's' => {
                let s = self.string_body()?;
                self.expect(b';')?;
                PhpValue::Str(s)
            }
            b'a' => {
                let n: usize = self.until(b':')?.parse().ok()?;
                self.expect(b'{')?;
                let mut a = Vec::with_capacity(n);
                for _ in 0..n {
                    let k = match self.value()? {
                        PhpValue::Int(i) => Key::Int(i),
                        PhpValue::Str(s) => Key::Str(s),
                        _ => return None,
                    };
                    a.push((k, self.value()?));
                }
                self.expect(b'}')?;
                PhpValue::Array(a)
            }
            b'O' => {
                let class = self.string_body()?;
                self.expect(b':')?;
                // keep the `n:{...}` body verbatim: find the matching brace by parsing it
                let start = self.i;
                let n: usize = self.until(b':')?.parse().ok()?;
                self.expect(b'{')?;
                for _ in 0..n * 2 {
                    self.value()?;
                }
                self.expect(b'}')?;
                PhpValue::Object(class, php_bytes_to_string(&self.b[start..self.i]))
            }
            _ => return None,
        })
    }
}

/// `unserialize()` of a string; None on malformed input.
pub fn unserialize(s: &str) -> Option<PhpValue> {
    let mut r = Reader { b: s.as_bytes(), i: 0 };
    r.value()
}

/// unserialize() of PHP bytes (binary strings in it become `php_bytes_to_string` strings)
pub fn unserialize_bytes(b: &[u8]) -> Option<PhpValue> {
    let mut r = Reader { b, i: 0 };
    r.value()
}

/// session.serialize_handler = php: `name|serialized` pairs
pub fn session_decode(s: &[u8]) -> Option<Vec<(String, PhpValue)>> {
    let mut r = Reader { b: s, i: 0 };
    let mut out = vec![];
    while r.i < r.b.len() {
        let name = r.until(b'|')?.to_string();
        out.push((name, r.value()?));
    }
    Some(out)
}

/// `session_encode()` for `session.serialize_handler = php`: `name|serialized` pairs.
pub fn session_encode(data: &[(String, PhpValue)]) -> Vec<u8> {
    let mut s = vec![];
    for (k, v) in data {
        s.extend_from_slice(k.as_bytes());
        s.push(b'|');
        v.serialize_bytes(&mut s);
    }
    s
}

/// First char of the range a byte string that is not UTF-8 is mapped to (one char per byte), so PHP
/// binary strings (random_bytes(), raw hashes) survive in a Rust `String`
const BINARY_BASE: u32 = 0x10FF00;

/// A PHP byte string as a Rust string: UTF-8 as it is, other bytes mapped one char per byte
pub fn php_bytes_to_string(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&x| char::from_u32(BINARY_BASE + x as u32).unwrap()).collect(),
    }
}

/// The PHP bytes of a string from `php_bytes_to_string`
pub fn php_string_to_bytes(s: &str) -> std::borrow::Cow<'_, [u8]> {
    if !s.is_empty() && s.chars().all(|c| (BINARY_BASE..=BINARY_BASE + 0xFF).contains(&(c as u32))) {
        std::borrow::Cow::Owned(s.chars().map(|c| (c as u32 - BINARY_BASE) as u8).collect())
    } else {
        std::borrow::Cow::Borrowed(s.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = r#"SecurityID|s:40:"e2622525352ad042e5db1123ed736707660cc050";HTTP_USER_AGENT|s:10:"curl/8.7.1";FormInfo|a:1:{s:25:"MemberLoginForm_LoginForm";a:1:{s:6:"result";s:316:"O:45:"SilverStripe\Core\Validation\ValidationResult":2:{s:8:"messages";a:1:{i:0;a:6:{s:7:"message";s:64:"The provided details don't seem to be correct. Please try again.";s:9:"fieldName";s:0:"";s:11:"messageType";s:3:"bad";s:11:"messageCast";s:4:"text";s:10:"modelClass";s:0:"";s:8:"recordID";N;}}s:7:"isValid";b:1;}";}}SessionForms|a:1:{s:15:"MemberLoginForm";a:2:{s:5:"Email";s:19:"editor@example.test";s:8:"Remember";b:0;}}loggedInAs|i:2;"#;
        let d = session_decode(s.as_bytes()).unwrap();
        assert_eq!(d.len(), 5);
        assert_eq!(session_encode(&d), s.as_bytes());
        let res = d[2].1.get("MemberLoginForm_LoginForm").unwrap().get("result").unwrap().as_str().unwrap();
        let obj = unserialize(res).unwrap();
        assert!(matches!(obj, PhpValue::Object(ref c, _) if c == "SilverStripe\\Core\\Validation\\ValidationResult"));
        assert_eq!(obj.to_serialized(), res);
    }

    #[test]
    fn binary() {
        let mut s = b"x|a:2:{s:4:\"salt\";s:3:\"".to_vec();
        s.extend_from_slice(&[0xff, 0x00, b'"']);
        s.extend_from_slice(b"\";s:2:\"");
        s.extend_from_slice(&[0xc3, 0x28]);
        s.extend_from_slice(b"\";i:1;}");
        let d = session_decode(&s).unwrap();
        assert_eq!(php_string_to_bytes(d[0].1.get("salt").unwrap().as_str().unwrap()).as_ref(), &[0xff, 0x00, b'"']);
        assert_eq!(session_encode(&d), s);
    }
}

/// PHP scalar semantics used by the ORM (DataObject change tracking, DBField::prepValueForDB)
impl PhpValue {

    /// `empty($value)`
    pub fn is_empty(&self) -> bool {
        !self.truthy()
    }

    /// `is_scalar($value)`
    pub fn is_scalar(&self) -> bool {
        matches!(self, PhpValue::Bool(_) | PhpValue::Int(_) | PhpValue::Float(_) | PhpValue::Str(_))
    }

    /// `(int)$value`
    pub fn to_int(&self) -> i64 {
        match self {
            PhpValue::Null => 0,
            PhpValue::Bool(b) => *b as i64,
            PhpValue::Int(i) => *i,
            PhpValue::Float(f) => *f as i64,
            PhpValue::Str(s) => {
                // leading numeric prefix, like PHP
                let t = s.trim_start();
                let end = t
                    .char_indices()
                    .take_while(|(i, c)| c.is_ascii_digit() || ((*c == '-' || *c == '+') && *i == 0) || *c == '.' || *c == 'e' || *c == 'E')
                    .map(|(i, c)| i + c.len_utf8())
                    .last()
                    .unwrap_or(0);
                let mut p = &t[..end];
                while !p.is_empty() {
                    if let Ok(i) = p.parse::<i64>() {
                        return i;
                    }
                    if let Ok(f) = p.parse::<f64>() {
                        return f as i64;
                    }
                    p = &p[..p.len() - 1];
                }
                0
            }
            PhpValue::Array(a) => !a.is_empty() as i64,
            PhpValue::Object(..) => 1,
        }
    }

    /// `(float)$value`
    pub fn to_float(&self) -> f64 {
        match self {
            PhpValue::Float(f) => *f,
            PhpValue::Str(s) => crate::php_ops::numeric_str(s).unwrap_or_else(|| self.to_int() as f64),
            _ => self.to_int() as f64,
        }
    }

}

