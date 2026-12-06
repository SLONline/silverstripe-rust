//! PHP value semantics used by ported code that works with `mixed` values and arrays:
//! `(string)` casts, truthiness, `is_numeric()`, loose `==`, `in_array()`, `array_merge()` and `json_encode()`.

use crate::php_serialize::{Key, PhpValue};

impl Key {
    /// PHP array key normalisation: canonical integer strings become int keys
    pub fn from_str(key: &str) -> Key {
        match key.parse::<i64>() {
            Ok(i) if i.to_string() == key => Key::Int(i),
            _ => Key::Str(key.to_string()),
        }
    }

    /// The key as a value (int or string), as `array_keys()` returns it.
    pub fn to_value(&self) -> PhpValue {
        match self {
            Key::Int(i) => PhpValue::Int(*i),
            Key::Str(s) => PhpValue::Str(s.clone()),
        }
    }
}

impl From<&str> for PhpValue {
    fn from(s: &str) -> Self {
        PhpValue::Str(s.to_string())
    }
}

impl From<String> for PhpValue {
    fn from(s: String) -> Self {
        PhpValue::Str(s)
    }
}

impl From<i64> for PhpValue {
    fn from(i: i64) -> Self {
        PhpValue::Int(i)
    }
}

impl From<bool> for PhpValue {
    fn from(b: bool) -> Self {
        PhpValue::Bool(b)
    }
}

impl<T: Into<PhpValue>> From<Option<T>> for PhpValue {
    fn from(o: Option<T>) -> Self {
        o.map(Into::into).unwrap_or(PhpValue::Null)
    }
}

/// `DBField::create_field('HTMLFragment', $html)` kept in a PhpValue: `Object(HTML_FRAGMENT, html)` (the string
/// value is the HTML, templates render it unescaped)
pub const HTML_FRAGMENT: &str = "SilverStripe\\ORM\\FieldType\\DBHTMLText";

impl PhpValue {
    /// `DBField::create_field('HTMLFragment', $html)`
    pub fn html_fragment(html: impl Into<String>) -> PhpValue {
        PhpValue::Object(HTML_FRAGMENT.into(), html.into())
    }

    /// `[]`
    pub fn arr() -> PhpValue {
        PhpValue::Array(vec![])
    }

    /// `[$a, $b, ...]`
    pub fn list(items: Vec<PhpValue>) -> PhpValue {
        PhpValue::Array(items.into_iter().enumerate().map(|(i, v)| (Key::Int(i as i64), v)).collect())
    }

    /// `['k' => $v, ...]`
    pub fn assoc(items: Vec<(&str, PhpValue)>) -> PhpValue {
        PhpValue::Array(items.into_iter().map(|(k, v)| (Key::from_str(k), v)).collect())
    }

    /// `is_null()`.
    pub fn is_null(&self) -> bool {
        matches!(self, PhpValue::Null)
    }

    /// `is_array()`.
    pub fn is_array(&self) -> bool {
        matches!(self, PhpValue::Array(_))
    }

    /// `is_string()`.
    pub fn is_string(&self) -> bool {
        matches!(self, PhpValue::Str(_))
    }

    /// The (key, value) entries of an array; empty for a non-array.
    pub fn entries(&self) -> &[(Key, PhpValue)] {
        match self {
            PhpValue::Array(a) => a,
            _ => &[],
        }
    }

    /// `array_keys()`
    pub fn keys(&self) -> Vec<PhpValue> {
        self.entries().iter().map(|(k, _)| k.to_value()).collect()
    }

    /// `array_values()`
    pub fn values(&self) -> Vec<PhpValue> {
        self.entries().iter().map(|(_, v)| v.clone()).collect()
    }

    /// `count()` of an array; 0 for a non-array.
    pub fn count(&self) -> usize {
        self.entries().len()
    }

    /// `$arr[] = $v`
    pub fn push(&mut self, v: PhpValue) {
        if !self.is_array() {
            *self = PhpValue::arr();
        }
        if let PhpValue::Array(a) = self {
            let next = a.iter().filter_map(|(k, _)| if let Key::Int(i) = k { Some(*i + 1) } else { None }).max().unwrap_or(0).max(0);
            a.push((Key::Int(next), v));
        }
    }

    /// `$arr[$key] = $v` with a typed key
    pub fn set_key(&mut self, key: Key, v: PhpValue) {
        if !self.is_array() {
            *self = PhpValue::arr();
        }
        if let PhpValue::Array(a) = self {
            match a.iter_mut().find(|(k, _)| *k == key) {
                Some(e) => e.1 = v,
                None => a.push((key, v)),
            }
        }
    }

    /// `array_key_exists()`: whether the array has `key`.
    pub fn has_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// `array_merge($this, $other)`: string keys overwrite in place, int keys are appended and renumbered
    pub fn merge(&self, other: &PhpValue) -> PhpValue {
        let mut out: Vec<(Key, PhpValue)> = vec![];
        let mut next = 0;
        for (k, v) in self.entries().iter().chain(other.entries()) {
            match k {
                Key::Int(_) => {
                    out.push((Key::Int(next), v.clone()));
                    next += 1;
                }
                Key::Str(_) => match out.iter_mut().find(|(ok, _)| ok == k) {
                    Some(e) => e.1 = v.clone(),
                    None => out.push((k.clone(), v.clone())),
                },
            }
        }
        PhpValue::Array(out)
    }

    /// `$a + $b` for arrays (keys of `$a` win)
    pub fn union(&self, other: &PhpValue) -> PhpValue {
        let mut out = self.entries().to_vec();
        for (k, v) in other.entries() {
            if !out.iter().any(|(ok, _)| ok == k) {
                out.push((k.clone(), v.clone()));
            }
        }
        PhpValue::Array(out)
    }

    /// `(bool)$v`
    pub fn truthy(&self) -> bool {
        match self {
            PhpValue::Null => false,
            PhpValue::Bool(b) => *b,
            PhpValue::Int(i) => *i != 0,
            PhpValue::Float(f) => *f != 0.0,
            PhpValue::Str(s) => !s.is_empty() && s != "0",
            PhpValue::Array(a) => !a.is_empty(),
            PhpValue::Object(..) => true,
        }
    }

    /// `(string)$v` (arrays become "Array")
    pub fn to_php_string(&self) -> String {
        match self {
            PhpValue::Null => String::new(),
            PhpValue::Bool(b) => if *b { "1".into() } else { String::new() },
            PhpValue::Int(i) => i.to_string(),
            PhpValue::Float(f) => float_to_string(*f),
            PhpValue::Str(s) => s.clone(),
            PhpValue::Array(_) => "Array".into(),
            PhpValue::Object(c, b) if c == HTML_FRAGMENT => b.clone(),
            PhpValue::Object(c, _) => c.clone(),
        }
    }

    /// `is_numeric($v)`
    pub fn is_numeric(&self) -> bool {
        match self {
            PhpValue::Int(_) | PhpValue::Float(_) => true,
            PhpValue::Str(s) => numeric_str(s).is_some(),
            _ => false,
        }
    }

    /// numeric value of an int, float or numeric string
    pub fn as_number(&self) -> Option<f64> {
        match self {
            PhpValue::Int(i) => Some(*i as f64),
            PhpValue::Float(f) => Some(*f),
            PhpValue::Str(s) => numeric_str(s),
            _ => None,
        }
    }

    /// PHP 8 loose comparison `$a == $b`
    pub fn loose_eq(&self, other: &PhpValue) -> bool {
        use PhpValue::*;
        match (self, other) {
            (Null, Null) => true,
            (Bool(_), _) | (_, Bool(_)) => self.truthy() == other.truthy(),
            (Null, Str(s)) | (Str(s), Null) => s.is_empty(),
            (Null, _) | (_, Null) => !self.truthy() && !other.truthy(),
            (Int(a), Int(b)) => a == b,
            (Int(_) | Float(_), Int(_) | Float(_)) => self.as_number() == other.as_number(),
            (Int(_) | Float(_), Str(s)) | (Str(s), Int(_) | Float(_)) => {
                let n = if let Str(_) = self { other } else { self };
                match numeric_str(s) {
                    Some(f) => n.as_number() == Some(f),
                    None => n.to_php_string() == *s,
                }
            }
            (Str(a), Str(b)) => match (numeric_str(a), numeric_str(b)) {
                (Some(x), Some(y)) => x == y,
                _ => a == b,
            },
            (Array(a), Array(b)) => {
                a.len() == b.len() && a.iter().all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v.loose_eq(v2)))
            }
            _ => false,
        }
    }

    /// `$a === $b`
    pub fn strict_eq(&self, other: &PhpValue) -> bool {
        self == other
    }

    /// `in_array($this, $haystack, $strict)`
    pub fn in_array(&self, haystack: &[PhpValue], strict: bool) -> bool {
        haystack.iter().any(|h| if strict { self.strict_eq(h) } else { self.loose_eq(h) })
    }

    /// `json_encode($v)` with default flags (escaped slashes and unicode)
    pub fn json_encode(&self) -> String {
        let mut out = String::new();
        self.json_into(&mut out);
        out
    }

    fn json_into(&self, out: &mut String) {
        match self {
            PhpValue::Null => out.push_str("null"),
            PhpValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            PhpValue::Int(i) => out.push_str(&i.to_string()),
            PhpValue::Float(f) => {
                let j = crate::view::field_type::php_float_to_json(*f);
                let zero_fraction = f.is_finite() && !j.contains(['.', 'e', 'E']);
                out.push_str(&j);
                if zero_fraction {
                    out.push_str(".0");
                }
            }
            PhpValue::Str(s) => out.push_str(&crate::view::dbfield::json_encode(s)),
            PhpValue::Array(a) => {
                let is_list = a.iter().enumerate().all(|(i, (k, _))| *k == Key::Int(i as i64));
                if is_list {
                    out.push('[');
                    for (i, (_, v)) in a.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        v.json_into(out);
                    }
                    out.push(']');
                } else {
                    out.push('{');
                    for (i, (k, v)) in a.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        let ks = match k {
                            Key::Int(n) => n.to_string(),
                            Key::Str(s) => s.clone(),
                        };
                        out.push_str(&crate::view::dbfield::json_encode(&ks));
                        out.push(':');
                        v.json_into(out);
                    }
                    out.push('}');
                }
            }
            PhpValue::Object(c, b) if c == HTML_FRAGMENT => out.push_str(&crate::view::dbfield::json_encode(b)),
            PhpValue::Object(..) => out.push_str("{}"),
        }
    }
}

impl PhpValue {
    /// `json_decode($json, true)` (None = invalid JSON)
    pub fn json_decode(json: &str) -> Option<PhpValue> {
        fn conv(v: &serde_json::Value) -> PhpValue {
            use serde_json::Value as J;
            match v {
                J::Null => PhpValue::Null,
                J::Bool(b) => PhpValue::Bool(*b),
                J::Number(n) => n.as_i64().map(PhpValue::Int).unwrap_or_else(|| PhpValue::Float(n.as_f64().unwrap_or(0.0))),
                J::String(s) => PhpValue::Str(s.clone()),
                J::Array(a) => PhpValue::list(a.iter().map(conv).collect()),
                J::Object(o) => PhpValue::Array(o.iter().map(|(k, v)| (Key::from_str(k), conv(v))).collect()),
            }
        }
        serde_json::from_str::<serde_json::Value>(json).ok().map(|v| conv(&v))
    }
}

/// `is_numeric()` for strings (leading/trailing whitespace allowed), returning the value
pub fn numeric_str(s: &str) -> Option<f64> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^[ \t\n\r\x0B\x0C]*[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?[ \t\n\r\x0B\x0C]*$").unwrap());
    if re.is_match(s) { s.trim().parse::<f64>().ok() } else { None }
}

/// `(string)$float` (precision = 14)
pub fn float_to_string(f: f64) -> String {
    crate::view::field_type::php_float_to_string(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose() {
        let s = |x: &str| PhpValue::str(x);
        assert!(PhpValue::Int(1).loose_eq(&s("1")));
        assert!(!PhpValue::Int(0).loose_eq(&s("a")));
        assert!(PhpValue::Null.loose_eq(&s("")));
        assert!(s("1.0").loose_eq(&s("1")));
        assert!(!s("abc").loose_eq(&s("ABC")));
        assert_eq!(float_to_string(0.1 + 0.2), "0.3");
        assert_eq!(float_to_string(1.5), "1.5");
        assert_eq!(PhpValue::assoc(vec![("a", PhpValue::Int(1)), ("b", PhpValue::str("x/y"))]).json_encode(), "{\"a\":1,\"b\":\"x\\/y\"}");
        assert_eq!(PhpValue::list(vec![PhpValue::Null]).json_encode(), "[null]");
    }
}

/// `(float)$string` – the leading numeric prefix of the string (0 when there is none)
pub fn float_cast_str(s: &str) -> f64 {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^[ \t\n\r\x0B\x0C]*[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?").unwrap());
    re.find(s).and_then(|m| m.as_str().trim_start().parse::<f64>().ok()).unwrap_or(0.0)
}

/// `round($value, $precision)` (half away from zero, with PHP's pre-rounding of the scaled value)
pub fn php_round(value: f64, precision: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let f = 10f64.powi(precision);
    let tmp = value * f;
    let pre: f64 = format!("{:.15e}", tmp).parse().unwrap_or(tmp);
    let r = pre.round();
    let out = r / f;
    if out.is_finite() { out } else { value }
}

/// `number_format($num, $decimals, '.', ',')`
pub fn number_format(num: f64, decimals: usize) -> String {
    let r = php_round(num, decimals as i32);
    let s = format!("{:.*}", decimals, r.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    if r < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.push('-');
    }
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if decimals > 0 {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// `strtotime($s, $now)` for the absolute formats forms use: `Y-m-d` / `Y/m/d` / `d.m.Y` dates, `H:i[:s[.frac]]`
/// times with an optional am/pm, `3pm`, and `now` / `today` / `midnight` / `noon` / `yesterday` / `tomorrow`
/// (a time without a date is on `now`'s day)
pub fn strtotime(s: &str, now: chrono::NaiveDateTime) -> Option<chrono::NaiveDateTime> {
    use chrono::{Duration, NaiveDate, NaiveTime};
    let s = s.trim().to_lowercase();
    match s.as_str() {
        "now" => return Some(now),
        "today" | "midnight" => return now.date().and_hms_opt(0, 0, 0),
        "noon" => return now.date().and_hms_opt(12, 0, 0),
        "yesterday" => return (now.date() - Duration::days(1)).and_hms_opt(0, 0, 0),
        "tomorrow" => return (now.date() + Duration::days(1)).and_hms_opt(0, 0, 0),
        _ => {}
    }
    // RFC 2822 / HTTP dates (`Wed, 21 Oct 2015 07:28:00 GMT`): the UTC time
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(&s.replace("gmt", "+0000").replace("utc", "+0000")) {
        return Some(d.naive_utc());
    }
    // `d.m.Y` (pointed date, 4-digit year) as `Y-m-d`
    static DMY: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let dmy = DMY.get_or_init(|| regex::Regex::new(r"^(\d{1,2})\.(\d{1,2})\.(\d{4})(.*)$").unwrap());
    let s = match dmy.captures(&s) {
        Some(c) => format!("{}-{}-{}{}", &c[3], &c[2], &c[1], &c[4]),
        None => s,
    };
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r"^(?:(\d{4})[-/](\d{1,2})[-/](\d{1,2}))?(?:(?:^|[ t]+)(?:(\d{1,2}):(\d{2})(?::(\d{2})(?:[.,]\d+)?)?|(\d{1,2})(?:\s*([ap])\.?m\.?))(?:\s*([ap])\.?m\.?)?)?$",
        )
        .unwrap()
    });
    let c = re.captures(&s)?;
    if c.get(1).is_none() && c.get(4).is_none() && c.get(7).is_none() {
        return None;
    }
    let date = match c.get(1) {
        Some(y) => {
            let month: u32 = c[2].parse().ok()?;
            let day: i64 = c[3].parse().ok()?;
            if !(1..=12).contains(&month) || !(0..=31).contains(&day) {
                return None;
            }
            NaiveDate::from_ymd_opt(y.as_str().parse().ok()?, month, 1)?.checked_add_signed(Duration::days(day - 1))?
        }
        None => now.date(),
    };
    let (mut h, m, sec, ampm): (u32, u32, u32, Option<&str>) = if let Some(h) = c.get(4) {
        (h.as_str().parse().ok()?, c[5].parse().ok()?, c.get(6).map_or(Some(0), |s| s.as_str().parse().ok())?, c.get(9).map(|m| m.as_str()))
    } else if let Some(h) = c.get(7) {
        (h.as_str().parse().ok()?, 0, 0, c.get(8).map(|m| m.as_str()))
    } else {
        (0, 0, 0, None)
    };
    if let Some(ap) = ampm {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if ap == "p" { 12 } else { 0 };
    }
    if m > 59 || sec > 59 {
        return None;
    }
    if h == 24 && m == 0 && sec == 0 {
        return date.and_hms_opt(0, 0, 0).map(|d| d + Duration::days(1));
    }
    Some(date.and_time(NaiveTime::from_hms_opt(h, m, sec)?))
}

/// The PHP request variable parser (`$_GET` / `$_POST` / parse_str()): `a[b][]=v` names become nested arrays,
/// `.` and ` ` in the base name become `_`, the last value of a repeated name wins.
pub fn parse_str_pairs(pairs: &[(String, String)]) -> PhpValue {
    let mut out = PhpValue::arr();
    for (name, value) in pairs {
        let name = name.trim_start_matches(' ');
        let (base, mut rest) = match name.find('[') {
            Some(i) if name[i..].contains(']') => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        let mut base: String = base.chars().map(|c| if c == ' ' || c == '.' { '_' } else { c }).collect();
        if rest.is_empty() {
            // an unmatched '[' is turned into '_' too
            if let Some(i) = base.find('[') {
                base.replace_range(i..=i, "_");
            }
        }
        if base.is_empty() {
            continue;
        }
        let mut keys: Vec<String> = vec![];
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            keys.push(stripped[..end].to_string());
            rest = &stripped[end + 1..];
        }
        let mut target = &mut out;
        let mut key = Some(base);
        for k in keys {
            let parent_key = key.take();
            let slot = match parent_key {
                Some(pk) => {
                    if !target.get(&pk).is_some_and(|v| v.is_array()) {
                        target.set(&pk, PhpValue::arr());
                    }
                    target.get_mut(&pk).unwrap()
                }
                None => {
                    target.push(PhpValue::arr());
                    let PhpValue::Array(a) = target else { unreachable!() };
                    &mut a.last_mut().unwrap().1
                }
            };
            target = slot;
            key = if k.is_empty() { None } else { Some(k) };
        }
        match key {
            Some(k) => target.set(&k, PhpValue::str(value.as_str())),
            None => target.push(PhpValue::str(value.as_str())),
        }
    }
    out
}

#[cfg(test)]
mod parse_str_tests {
    use super::*;

    #[test]
    fn nested() {
        let p = |a: &str, b: &str| (a.to_string(), b.to_string());
        let v = parse_str_pairs(&[p("Password[_Password]", "x"), p("Password[_ConfirmPassword]", "y"), p("a.b", "1"), p("l[]", "1"), p("l[]", "2")]);
        assert_eq!(v.get("Password").and_then(|p| p.get("_ConfirmPassword")).and_then(|v| v.as_str()), Some("y"));
        assert_eq!(v.get("a_b").and_then(|v| v.as_str()), Some("1"));
        assert_eq!(v.get("l").map(|l| l.count()), Some(2));
    }
}

/// The components of parse_url() (None = not present)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedUrl {
    /// `PHP_URL_SCHEME`.
    pub scheme: Option<String>,
    /// `PHP_URL_HOST`.
    pub host: Option<String>,
    /// `PHP_URL_PORT`.
    pub port: Option<u16>,
    /// `PHP_URL_USER`.
    pub user: Option<String>,
    /// `PHP_URL_PASS`.
    pub pass: Option<String>,
    /// `PHP_URL_PATH`.
    pub path: Option<String>,
    /// `PHP_URL_QUERY` (without `?`).
    pub query: Option<String>,
    /// `PHP_URL_FRAGMENT` (without `#`).
    pub fragment: Option<String>,
}

/// parse_url($url): php_url_parse_ex2() of ext/standard/url.c; None where PHP returns false
pub fn parse_url(url: &str) -> Option<ParsedUrl> {
    let b = url.as_bytes();
    let ue = b.len();
    let mut ret = ParsedUrl::default();
    let cs = |from: usize, to: usize| -> String { url[from..to].chars().map(|c| if (c as u32) < 32 || c as u32 == 127 { '_' } else { c }).collect() };
    let strcspn = |from: usize, set: &[u8]| -> usize { (from..ue).find(|&i| set.contains(&b[i])).unwrap_or(ue) };
    let is_rel = |s: usize| s + 1 < ue && b[s] == b'/' && b[s + 1] == b'/';
    // strtol() of a port: leading space and a sign allowed, digits up to the first other character
    let strtol = |from: usize, to: usize| -> Option<i64> {
        let t = url[from..to].trim_start_matches([' ', '\t', '\n', '\r', '\u{0B}', '\u{0C}']);
        let (neg, t) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        let v: i64 = digits.parse().ok()?;
        Some(if neg { -v } else { v })
    };
    enum Next {
        Port(usize),
        Host,
        Path,
    }
    let mut s = 0usize;
    let mut has_port = false;
    let colon = b.iter().position(|&c| c == b':');
    let next = match colon {
        Some(e) if e != 0 => {
            if let Some(_bad) = b[..e].iter().find(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))) {
                if e + 1 < ue && e < strcspn(0, b"?#") {
                    Next::Port(e)
                } else if is_rel(s) {
                    s += 2;
                    Next::Host
                } else {
                    Next::Path
                }
            } else if e + 1 == ue {
                // only scheme is available
                ret.scheme = Some(cs(s, e));
                return Some(ret);
            } else if b[e + 1] != b'/' {
                // a port (a.com:80) or a scheme like mailto: without a slash
                let mut p = e + 1;
                while p < ue && b[p].is_ascii_digit() {
                    p += 1;
                }
                if (p == ue || b[p] == b'/') && p - e < 7 {
                    Next::Port(e)
                } else {
                    ret.scheme = Some(cs(s, e));
                    s = e + 1;
                    Next::Path
                }
            } else {
                ret.scheme = Some(cs(s, e));
                if e + 2 < ue && b[e + 2] == b'/' {
                    s = e + 3;
                    let file = ret.scheme.as_deref().is_some_and(|x| x.eq_ignore_ascii_case("file"));
                    if file && e + 3 < ue && b[e + 3] == b'/' {
                        // windows drive letters: file:///c:/somedir/file.txt
                        if e + 5 < ue && b[e + 5] == b':' {
                            s = e + 4;
                        }
                        Next::Path
                    } else {
                        Next::Host
                    }
                } else {
                    s = e + 1;
                    Next::Path
                }
            }
        }
        // no scheme; starts with colon: look for port
        Some(e) => Next::Port(e),
        None if is_rel(s) => {
            s += 2;
            Next::Host
        }
        None => Next::Path,
    };
    let next = match next {
        Next::Port(e) => {
            let p = e + 1;
            let mut pp = p;
            while pp < ue && pp - p < 6 && b[pp].is_ascii_digit() {
                pp += 1;
            }
            if pp - p > 0 && pp - p < 6 && (pp == ue || b[pp] == b'/') {
                match strtol(p, pp) {
                    Some(port) if (0..=65535).contains(&port) => {
                        has_port = true;
                        ret.port = Some(port as u16);
                        if is_rel(s) {
                            s += 2;
                        }
                        Next::Host
                    }
                    _ => return None,
                }
            } else if p == pp && pp == ue {
                return None;
            } else if is_rel(s) {
                s += 2;
                Next::Host
            } else {
                Next::Path
            }
        }
        n => n,
    };
    if let Next::Host = next {
        let e = strcspn(s, b"/?#");
        // check for login and password
        if let Some(at) = (s..e).rev().find(|&i| b[i] == b'@') {
            match (s..at).find(|&i| b[i] == b':') {
                Some(pp) => {
                    ret.user = Some(cs(s, pp));
                    ret.pass = Some(cs(pp + 1, at));
                }
                None => ret.user = Some(cs(s, at)),
            }
            s = at + 1;
        }
        // check for port (not in an IPv6 address)
        let p = if s < ue && b[s] == b'[' && e > 0 && b[e - 1] == b']' { None } else { (s..e).rev().find(|&i| b[i] == b':') };
        let host_end = match p {
            Some(p) => {
                if !has_port {
                    let p1 = p + 1;
                    if e - p1 > 5 {
                        return None;
                    } else if e > p1 {
                        match strtol(p1, e) {
                            Some(port) if (0..=65535).contains(&port) => {
                                ret.port = Some(port as u16);
                            }
                            _ => return None,
                        }
                    }
                }
                p
            }
            None => e,
        };
        // check if we have a valid host, if we don't reject the string as url
        if host_end <= s {
            return None;
        }
        ret.host = Some(cs(s, host_end));
        if e == ue {
            return Some(ret);
        }
        s = e;
    }
    // just_path
    let mut e = ue;
    if let Some(p) = (s..e).find(|&i| b[i] == b'#') {
        ret.fragment = Some(cs(p + 1, e));
        e = p;
    }
    if let Some(p) = (s..e).find(|&i| b[i] == b'?') {
        ret.query = Some(cs(p + 1, e));
        e = p;
    }
    if s < e || s == ue {
        ret.path = Some(cs(s, e));
    }
    Some(ret)
}

/// `setcookie($name, $value, ['expires', 'path', 'domain', 'secure', 'httponly', 'samesite'])`:
/// the `Set-Cookie` header value PHP sends; `None` when PHP refuses the name. A false or empty
/// value deletes the cookie. The value is encoded with rawurlencode().
#[allow(clippy::too_many_arguments)]
pub fn setcookie(name: &str, value: Option<&str>, expires: i64, path: &str, domain: &str, secure: bool, httponly: bool, samesite: &str) -> Option<String> {
    if name.is_empty() || name.contains(['=', ',', ';', ' ', '\t', '\r', '\n', '\u{0B}', '\u{0C}']) {
        return None;
    }
    if path.contains([',', ';', ' ', '\t', '\r', '\n', '\u{0B}', '\u{0C}']) || domain.contains([',', ';', ' ', '\t', '\r', '\n', '\u{0B}', '\u{0C}']) {
        return None;
    }
    let mut s = match value.filter(|v| !v.is_empty()) {
        None => format!("{name}=deleted; expires=Thu, 01 Jan 1970 00:00:01 GMT; Max-Age=0"),
        Some(v) => {
            let mut s = format!("{name}={}", crate::control::rawurlencode(v));
            if expires > 0 {
                let t = chrono::DateTime::from_timestamp(expires, 0).unwrap_or_default();
                let max_age = (expires - chrono::Utc::now().timestamp()).max(0);
                s.push_str(&format!("; expires={}; Max-Age={max_age}", t.format("%a, %d %b %Y %H:%M:%S GMT")));
            }
            s
        }
    };
    if !path.is_empty() {
        s.push_str(&format!("; path={path}"));
    }
    if !domain.is_empty() {
        s.push_str(&format!("; domain={domain}"));
    }
    if secure {
        s.push_str("; secure");
    }
    if httponly {
        s.push_str("; HttpOnly");
    }
    if !samesite.is_empty() {
        s.push_str(&format!("; SameSite={samesite}"));
    }
    Some(s)
}
