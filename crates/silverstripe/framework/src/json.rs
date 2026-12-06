//! PHP arrays as `json_encode()` sees them: ordered maps (insertion order is kept like a PHP
//! array) and lists. Used for the CMS client config, FormSchema and JSON API responses.

use crate::view::dbfield::json_encode as json_string;

/// A JSON value, built like the PHP array/scalar passed to `json_encode()`.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A string.
    Str(String),
    /// a PHP list (`[0 => .., 1 => ..]`)
    List(Vec<Json>),
    /// an associative PHP array, in insertion order
    Map(Vec<(String, Json)>),
    /// `new \stdClass()` – encodes as `{}`
    EmptyObject,
}

impl Json {
    /// A `Json::Str` from anything convertible to a `String`.
    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    /// `[]` used as an object (json_encode of an empty array gives `[]`)
    pub fn map() -> Json {
        Json::Map(vec![])
    }

    /// The value under `key` of a `Map` (`None` for a missing key or a non-map).
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Mutable access to the value under `key` of a `Map` (`None` for a missing key or a non-map).
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        match self {
            Json::Map(m) => m.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// `$array[$key] = $value` – an existing key keeps its position
    pub fn set(&mut self, key: &str, value: Json) {
        if !matches!(self, Json::Map(_)) {
            *self = Json::map();
        }
        if let Json::Map(m) = self {
            match m.iter_mut().find(|(k, _)| k == key) {
                Some(e) => e.1 = value,
                None => m.push((key.to_string(), value)),
            }
        }
    }

    /// `$array[$a][$b] = $value` (creates the intermediate arrays)
    pub fn set_path(&mut self, path: &[&str], value: Json) {
        match path {
            [] => *self = value,
            [k] => self.set(k, value),
            [k, rest @ ..] => {
                if self.get(k).is_none() {
                    self.set(k, Json::map());
                }
                self.get_mut(k).unwrap().set_path(rest, value);
            }
        }
    }

    /// `array_merge($this, $other)` for string keys: later values win, existing keys keep their place
    pub fn merge(&mut self, other: Json) {
        if let Json::Map(o) = other {
            for (k, v) in o {
                self.set(&k, v);
            }
        }
    }

    /// `ArrayLib::array_merge_recursive()`: nested arrays merge, scalars are replaced
    pub fn merge_recursive(&mut self, other: Json) {
        let Json::Map(o) = other else { return };
        for (k, v) in o {
            match (self.get_mut(&k), v) {
                (Some(existing @ Json::Map(_)), v @ Json::Map(_)) => existing.merge_recursive(v),
                (_, v) => self.set(&k, v),
            }
        }
    }

    /// `json_encode($value)` with the default flags (`/` and non-ASCII escaped)
    pub fn encode(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, &json_string);
        out
    }

    /// `json_encode($v, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)` (AdminController::jsonSuccess())
    pub fn encode_unescaped(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, &json_string_unescaped);
        out
    }

    fn write(&self, out: &mut String, string: &dyn Fn(&str) -> String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Float(f) => {
                // serialize_precision = -1: shortest round-trip representation, whole numbers get `.0`
                if f.fract() == 0.0 && f.is_finite() {
                    out.push_str(&format!("{f:.1}"));
                } else {
                    out.push_str(&f.to_string());
                }
            }
            Json::Str(s) => out.push_str(&string(s)),
            Json::List(l) => {
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out, string);
                }
                out.push(']');
            }
            Json::EmptyObject => out.push_str("{}"),
            Json::Map(m) if m.is_empty() => out.push_str("[]"),
            Json::Map(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&string(k));
                    out.push(':');
                    v.write(out, string);
                }
                out.push('}');
            }
        }
    }
}

/// a JSON string with JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE (U+2028/U+2029 stay escaped)
fn json_string_unescaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Json::Str(s.to_string())
    }
}

impl From<String> for Json {
    fn from(s: String) -> Json {
        Json::Str(s)
    }
}

impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Bool(b)
    }
}

impl From<i64> for Json {
    fn from(i: i64) -> Json {
        Json::Int(i)
    }
}

/// `json!`-like builder for ordered maps: `obj([("a", 1.into()), ...])`
pub fn obj<const N: usize>(entries: [(&str, Json); N]) -> Json {
    Json::Map(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_php() {
        let mut j = obj([("url", "admin/pages".into()), ("n", Json::Int(3)), ("e", Json::map())]);
        j.merge_recursive(obj([("x", true.into()), ("url", "a\\b".into())]));
        assert_eq!(j.encode(), r#"{"url":"a\\b","n":3,"e":[],"x":true}"#);
        assert_eq!(Json::Float(48.0).encode(), "48.0");
        assert_eq!(Json::str("é/").encode(), r#""\u00e9\/""#);
    }
}
