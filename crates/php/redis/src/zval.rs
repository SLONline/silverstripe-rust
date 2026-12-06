//! The PHP values the generic `\Redis` methods take and return: scalars, binary strings and ordered
//! arrays with PHP's key rules (a decimal integer string key is an integer key), and PHP's conversions
//! between them (string casts, numeric strings, the float formats).

use std::collections::HashMap;

pub use php_igbinary::php_double;

/// an array key
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// An integer key.
    Int(i64),
    /// A string key.
    Str(Vec<u8>),
}

impl Key {
    /// a string as an array key: "12" is 12, "012" or "1.5" stay strings (ZEND_HANDLE_NUMERIC_STR)
    pub fn from_bytes(b: &[u8]) -> Key {
        match numeric_key(b) {
            Some(i) => Key::Int(i),
            None => Key::Str(b.to_vec()),
        }
    }

    /// The key as a string (`(string)$key`).
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Key::Int(i) => i.to_string().into_bytes(),
            Key::Str(s) => s.clone(),
        }
    }
}

fn numeric_key(b: &[u8]) -> Option<i64> {
    let digits = b.strip_prefix(b"-").unwrap_or(b);
    if digits.is_empty() || digits.len() > 20 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if (digits[0] == b'0' && digits.len() > 1) || b == b"-0" {
        return None;
    }
    std::str::from_utf8(b).ok()?.parse().ok()
}

/// an ordered PHP array
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhpArray {
    entries: Vec<(Key, Zval)>,
    index: HashMap<Key, usize>,
    next: i64,
}

impl PhpArray {
    /// An empty array.
    pub fn new() -> PhpArray {
        PhpArray::default()
    }

    /// $a[] = $v
    pub fn push(&mut self, v: Zval) {
        let k = Key::Int(self.next);
        self.set(k, v);
    }

    /// $a[$k] = $v
    pub fn set(&mut self, k: Key, v: Zval) {
        if let Key::Int(i) = k
            && i >= self.next
        {
            self.next = i.saturating_add(1);
        }
        match self.index.get(&k) {
            Some(&i) => self.entries[i].1 = v,
            None => {
                self.index.insert(k.clone(), self.entries.len());
                self.entries.push((k, v));
            }
        }
    }

    /// $a["string key"] = $v (with the numeric string rule)
    pub fn set_str(&mut self, k: &[u8], v: Zval) {
        self.set(Key::from_bytes(k), v);
    }

    /// `$a[$key]` (`None` when the key is not set).
    pub fn get(&self, k: &Key) -> Option<&Zval> {
        self.index.get(k).map(|&i| &self.entries[i].1)
    }

    /// `$a[$key]` with a string key converted the way PHP does (`"12"` is the int key `12`).
    pub fn get_str(&self, k: &str) -> Option<&Zval> {
        self.get(&Key::from_bytes(k.as_bytes()))
    }

    /// `count($a)`.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the array has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries in order.
    pub fn iter(&self) -> impl Iterator<Item = (&Key, &Zval)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    /// The values in order.
    pub fn values(&self) -> impl Iterator<Item = &Zval> {
        self.entries.iter().map(|(_, v)| v)
    }

    /// The values in order, consuming the array.
    pub fn into_values(self) -> impl Iterator<Item = Zval> {
        self.entries.into_iter().map(|(_, v)| v)
    }

    /// zend_hash_index_find(0..)
    pub fn index(&self, i: usize) -> Option<&Zval> {
        self.get(&Key::Int(i as i64))
    }

    /// a list of the values
    pub fn list(items: impl IntoIterator<Item = Zval>) -> PhpArray {
        let mut a = PhpArray::new();
        for v in items {
            a.push(v);
        }
        a
    }
}

/// a PHP value
#[derive(Clone, Debug, PartialEq)]
pub enum Zval {
    /// `null`.
    Null,
    /// A bool.
    Bool(bool),
    /// An int.
    Long(i64),
    /// A float.
    Double(f64),
    /// A binary string.
    Str(Vec<u8>),
    /// An array.
    Arr(PhpArray),
    /// an object: the `\Redis` itself (multi / pipeline mode), or another class by name
    Object(String),
}

impl From<&str> for Zval {
    fn from(s: &str) -> Zval {
        Zval::Str(s.as_bytes().to_vec())
    }
}

impl From<String> for Zval {
    fn from(s: String) -> Zval {
        Zval::Str(s.into_bytes())
    }
}

impl From<Vec<u8>> for Zval {
    fn from(s: Vec<u8>) -> Zval {
        Zval::Str(s)
    }
}

impl From<i64> for Zval {
    fn from(i: i64) -> Zval {
        Zval::Long(i)
    }
}

impl From<bool> for Zval {
    fn from(b: bool) -> Zval {
        Zval::Bool(b)
    }
}

impl From<PhpArray> for Zval {
    fn from(a: PhpArray) -> Zval {
        Zval::Arr(a)
    }
}

impl Zval {
    /// A string value from bytes or text.
    pub fn str(s: impl AsRef<[u8]>) -> Zval {
        Zval::Str(s.as_ref().to_vec())
    }

    /// Whether the value is `null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Zval::Null)
    }

    /// The array, if the value is one.
    pub fn as_array(&self) -> Option<&PhpArray> {
        match self {
            Zval::Arr(a) => Some(a),
            _ => None,
        }
    }

    /// zval_get_string() without the warning: arrays are "Array"
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Zval::Null | Zval::Bool(false) => vec![],
            Zval::Bool(true) => b"1".to_vec(),
            Zval::Long(i) => i.to_string().into_bytes(),
            Zval::Double(f) => php_double(*f).into_bytes(),
            Zval::Str(s) => s.clone(),
            Zval::Arr(_) => b"Array".to_vec(),
            Zval::Object(c) => c.clone().into_bytes(),
        }
    }

    /// The string cast of the value as UTF-8 (invalid bytes replaced).
    pub fn to_string_lossy(&self) -> String {
        String::from_utf8_lossy(&self.to_bytes()).into_owned()
    }

    /// zval_get_long()
    pub fn to_long(&self) -> i64 {
        match self {
            Zval::Null | Zval::Bool(false) => 0,
            Zval::Bool(true) => 1,
            Zval::Long(i) => *i,
            Zval::Double(f) => double_to_long(*f),
            Zval::Str(s) => match numeric_prefix(s) {
                Some(Number::Long(i)) => i,
                Some(Number::Double(f)) => double_to_long(f),
                None => 0,
            },
            Zval::Arr(a) => !a.is_empty() as i64,
            Zval::Object(_) => 1,
        }
    }

    /// zval_get_double()
    pub fn to_double(&self) -> f64 {
        match self {
            Zval::Double(f) => *f,
            Zval::Str(s) => match numeric_prefix(s) {
                Some(Number::Long(i)) => i as f64,
                Some(Number::Double(f)) => f,
                None => 0.0,
            },
            z => z.to_long() as f64,
        }
    }

    /// zend_is_true()
    pub fn truthy(&self) -> bool {
        match self {
            Zval::Null => false,
            Zval::Bool(b) => *b,
            Zval::Long(i) => *i != 0,
            Zval::Double(f) => *f != 0.0,
            Zval::Str(s) => !(s.is_empty() || s == b"0"),
            Zval::Arr(a) => !a.is_empty(),
            Zval::Object(_) => true,
        }
    }

    /// the type name of PHP's error messages (zend_zval_value_name)
    pub fn type_name(&self) -> &'static str {
        match self {
            Zval::Null => "null",
            Zval::Bool(true) => "true",
            Zval::Bool(false) => "false",
            Zval::Long(_) => "int",
            Zval::Double(_) => "float",
            Zval::Str(_) => "string",
            Zval::Arr(_) => "array",
            Zval::Object(_) => "object",
        }
    }

    /// the line format of tools/redis-php.php: null, true, 5, float(1.5), "esc", [k=>v, ...], object(C)
    pub fn dump(&self) -> String {
        match self {
            Zval::Null => "null".into(),
            Zval::Bool(b) => b.to_string(),
            Zval::Long(i) => i.to_string(),
            Zval::Double(f) => format!("float({})", var_export_double(*f)),
            Zval::Str(s) => format!("\"{}\"", escape(s)),
            Zval::Arr(a) => {
                let parts: Vec<String> = a
                    .iter()
                    .map(|(k, v)| {
                        let k = match k {
                            Key::Int(i) => i.to_string(),
                            Key::Str(s) => format!("\"{}\"", escape(s)),
                        };
                        format!("{k}=>{}", v.dump())
                    })
                    .collect();
                format!("[{}]", parts.join(", "))
            }
            Zval::Object(c) => format!("object({c})"),
        }
    }
}

/// the escapes of the dump: printable ASCII as is (\" and \\ escaped), other bytes \xHH
pub fn escape(s: &[u8]) -> String {
    let mut out = String::new();
    for &c in s {
        match c {
            b'"' | b'\\' => {
                out.push('\\');
                out.push(c as char);
            }
            0x20..=0x7e => out.push(c as char),
            _ => out.push_str(&format!("\\x{c:02x}")),
        }
    }
    out
}

/// var_export() of a float: as serialize(), with ".0" for an integral value
pub fn var_export_double(f: f64) -> String {
    let s = php_double(f);
    if s.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
        format!("{s}.0")
    } else {
        s
    }
}

/// zend_dval_to_lval(): out of range (or NaN) is 0 (PHP 8 on 64 bit, modular arithmetic is not used)
pub fn double_to_long(f: f64) -> i64 {
    if !f.is_finite() || f >= 9.223372036854775808e18 || f < -9.223372036854775808e18 {
        0
    } else {
        f as i64
    }
}

/// a number of a numeric string
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// An integer.
    Long(i64),
    /// A float.
    Double(f64),
}

/// is_numeric_string(): the whole string (leading whitespace and trailing whitespace allowed) is an
/// integer or a float; an integer out of the 64 bit range is a float
pub fn numeric_string(s: &[u8]) -> Option<Number> {
    let (n, used) = parse_number(s)?;
    let rest = &s[used..];
    rest.iter().all(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')).then_some(n)
}

/// the leading number of a string, as (string)→number conversions take it
pub fn numeric_prefix(s: &[u8]) -> Option<Number> {
    parse_number(s).map(|(n, _)| n)
}

fn parse_number(s: &[u8]) -> Option<(Number, usize)> {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c') {
        i += 1;
    }
    let start = i;
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        i += 1;
    }
    let int_start = i;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut is_double = false;
    let mut frac_digits = 0;
    if i < s.len() && s[i] == b'.' {
        let mut j = i + 1;
        while j < s.len() && s[j].is_ascii_digit() {
            j += 1;
        }
        frac_digits = j - i - 1;
        if int_digits > 0 || frac_digits > 0 {
            is_double = true;
            i = j;
        }
    }
    if int_digits == 0 && frac_digits == 0 {
        return None;
    }
    if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
        let mut j = i + 1;
        if j < s.len() && (s[j] == b'-' || s[j] == b'+') {
            j += 1;
        }
        if j < s.len() && s[j].is_ascii_digit() {
            while j < s.len() && s[j].is_ascii_digit() {
                j += 1;
            }
            is_double = true;
            i = j;
        }
    }
    let text = std::str::from_utf8(&s[start..i]).ok()?;
    if !is_double {
        if let Ok(v) = text.parse::<i64>() {
            return Some((Number::Long(v), i));
        }
    }
    Some((Number::Double(text.parse::<f64>().ok()?), i))
}

/// C's atof(): the leading float of the string, 0.0 without one
pub fn atof(s: &[u8]) -> f64 {
    let mut i = 0;
    while i < s.len() && s[i].is_ascii_whitespace() {
        i += 1;
    }
    let t = &s[i..];
    let lower: Vec<u8> = t.iter().take(9).map(|c| c.to_ascii_lowercase()).collect();
    for (word, v) in [(&b"+infinity"[..], f64::INFINITY), (b"-infinity", f64::NEG_INFINITY), (b"infinity", f64::INFINITY), (b"+inf", f64::INFINITY), (b"-inf", f64::NEG_INFINITY), (b"inf", f64::INFINITY), (b"nan", f64::NAN), (b"+nan", f64::NAN), (b"-nan", f64::NAN)] {
        if lower.starts_with(word) {
            return v;
        }
    }
    match parse_number(t) {
        Some((Number::Long(i), _)) => i as f64,
        Some((Number::Double(f), _)) => f,
        None => 0.0,
    }
}

/// C's atoi() / strtol(…, 10): the leading integer, saturating (strtol), 0 without one
pub fn atol(s: &[u8]) -> i64 {
    let mut i = 0;
    while i < s.len() && s[i].is_ascii_whitespace() {
        i += 1;
    }
    let neg = i < s.len() && s[i] == b'-';
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        i += 1;
    }
    let mut v: i64 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        let d = (s[i] - b'0') as i64;
        v = if neg { v.saturating_mul(10).saturating_sub(d) } else { v.saturating_mul(10).saturating_add(d) };
        i += 1;
    }
    v
}

/// printf("%.17g", f) as C formats it
pub fn fmt_g17(f: f64) -> String {
    fmt_g(f, 17)
}

/// `printf("%.<precision>g", f)`
pub fn fmt_g(f: f64, precision: usize) -> String {
    if f.is_nan() {
        return if f.is_sign_negative() { "-nan".into() } else { "nan".into() };
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let p = precision.max(1);
    if f == 0.0 {
        return if f.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{:.*e}", p - 1, f);
    let (mantissa, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if exp < -4 || exp >= p as i32 {
        format!("{}e{}{:02}", strip(mantissa), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        let decimals = (p as i32 - 1 - exp).max(0) as usize;
        strip(&format!("{:.*}", decimals, f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_numbers() {
        assert_eq!(Key::from_bytes(b"12"), Key::Int(12));
        assert_eq!(Key::from_bytes(b"012"), Key::Str(b"012".to_vec()));
        assert_eq!(Key::from_bytes(b"-0"), Key::Str(b"-0".to_vec()));
        assert_eq!(numeric_string(b" 1.5 "), Some(Number::Double(1.5)));
        assert_eq!(numeric_string(b"12a"), None);
        assert_eq!(numeric_string(b"99999999999999999999"), Some(Number::Double(1e20)));
        assert_eq!(atof(b"1.5abc"), 1.5);
        assert_eq!(atof(b"+OK"), 0.0);
        assert_eq!(atol(b"12x"), 12);
        assert_eq!(fmt_g17(0.1), "0.10000000000000001");
        assert_eq!(fmt_g17(1.5), "1.5");
        assert_eq!(fmt_g17(1.0), "1");
        assert_eq!(fmt_g17(1e20), "1e+20");
        assert_eq!(fmt_g17(1e-5), "1.0000000000000001e-05");
        assert_eq!(var_export_double(1.0), "1.0");
        assert_eq!(var_export_double(0.1), "0.1");
    }
}
