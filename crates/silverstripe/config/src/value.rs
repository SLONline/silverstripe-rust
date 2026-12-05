//! A PHP value as the config holds it: scalars and ordered arrays with int or string keys (the
//! semantics of a PHP array: `$a[] = …` appends after the highest int key, numeric string keys are ints).

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Int(i64),
    Str(String),
}

impl Key {
    /// A string key the way PHP stores it: a canonical decimal integer string becomes an int key
    pub fn from_str_key(s: &str) -> Key {
        let canonical = !s.is_empty()
            && (s == "0" || (!s.starts_with('0') && !s.starts_with("-0") && s != "-"))
            && s.strip_prefix('-').unwrap_or(s).bytes().all(|b| b.is_ascii_digit());
        match canonical.then(|| s.parse::<i64>().ok()).flatten() {
            Some(i) => Key::Int(i),
            None => Key::Str(s.to_string()),
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            Key::Int(i) => i.to_string(),
            Key::Str(s) => s.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhpArray {
    entries: Vec<(Key, ConfigValue)>,
    next_index: i64,
}

impl PhpArray {
    pub fn new() -> PhpArray {
        PhpArray::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Key, ConfigValue)> {
        self.entries.iter()
    }

    pub fn get(&self, key: &Key) -> Option<&ConfigValue> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn get_str(&self, key: &str) -> Option<&ConfigValue> {
        self.get(&Key::from_str_key(key))
    }

    pub fn contains_key(&self, key: &Key) -> bool {
        self.entries.iter().any(|(k, _)| k == key)
    }

    /// `$a[$key] = $value`
    pub fn insert(&mut self, key: Key, value: ConfigValue) {
        if let Key::Int(i) = key {
            if i >= self.next_index {
                self.next_index = i.saturating_add(1);
            }
        }
        match self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    /// `$a[] = $value`
    pub fn push(&mut self, value: ConfigValue) {
        let k = Key::Int(self.next_index);
        self.insert(k, value);
    }

    pub fn remove(&mut self, key: &Key) -> Option<ConfigValue> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(i).1)
    }

    /// array_is_list(): keys 0..n-1 in order
    pub fn is_list(&self) -> bool {
        self.entries.iter().enumerate().all(|(i, (k, _))| *k == Key::Int(i as i64))
    }
}

impl FromIterator<(Key, ConfigValue)> for PhpArray {
    fn from_iter<T: IntoIterator<Item = (Key, ConfigValue)>>(iter: T) -> Self {
        let mut a = PhpArray::new();
        for (k, v) in iter {
            a.insert(k, v);
        }
        a
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ConfigValue {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(PhpArray),
}

impl ConfigValue {
    pub fn as_array(&self) -> Option<&PhpArray> {
        match self {
            ConfigValue::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ConfigValue::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, ConfigValue::Null)
    }

    /// PHP empty()
    pub fn is_empty(&self) -> bool {
        match self {
            ConfigValue::Null => true,
            ConfigValue::Bool(b) => !b,
            ConfigValue::Int(i) => *i == 0,
            ConfigValue::Float(f) => *f == 0.0,
            ConfigValue::Str(s) => s.is_empty() || s == "0",
            ConfigValue::Array(a) => a.is_empty(),
        }
    }

    /// (string) cast
    pub fn to_php_string(&self) -> String {
        match self {
            ConfigValue::Null => String::new(),
            ConfigValue::Bool(b) => if *b { "1".into() } else { String::new() },
            ConfigValue::Int(i) => i.to_string(),
            ConfigValue::Float(f) => format_float(*f),
            ConfigValue::Str(s) => s.clone(),
            ConfigValue::Array(_) => "Array".into(),
        }
    }

    /// json_encode() with JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION (compact)
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            ConfigValue::Null => out.push_str("null"),
            ConfigValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            ConfigValue::Int(i) => {
                let _ = write!(out, "{i}");
            }
            ConfigValue::Float(f) => {
                let s = format_float(*f);
                out.push_str(&s);
                if !s.contains(['.', 'e', 'E']) {
                    out.push_str(".0");
                }
            }
            ConfigValue::Str(s) => json_string(s, out),
            ConfigValue::Array(a) if a.is_list() => {
                out.push('[');
                for (i, (_, v)) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write_json(out);
                }
                out.push(']');
            }
            ConfigValue::Array(a) => {
                out.push('{');
                for (i, (k, v)) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_string(&k.as_string(), out);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

fn format_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_array_keys() {
        assert_eq!(Key::from_str_key("12"), Key::Int(12));
        assert_eq!(Key::from_str_key("012"), Key::Str("012".into()));
        let mut a = PhpArray::new();
        a.insert(Key::Int(5), ConfigValue::Int(1));
        a.push(ConfigValue::Int(2));
        assert_eq!(a.get(&Key::Int(6)), Some(&ConfigValue::Int(2)));
    }
}
