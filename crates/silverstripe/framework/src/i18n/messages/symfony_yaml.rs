//! Symfony\Component\Yaml\Dumper with Inline::dump() and Escaper, as YamlWriter uses them
//! (no flags). Not a SilverStripe class: the vendor library the writer calls.

use serde_json::{Map, Value};

use crate::i18n::text_collection::source_config::is_int_key;

/// `Symfony\Component\Yaml\Dumper`: dumps a value as block-style YAML.
pub struct Dumper {
    indentation: usize,
}

impl Dumper {
    /// `Dumper::__construct($indentation)`: number of spaces per nesting level.
    pub fn new(indentation: usize) -> Self {
        Dumper { indentation }
    }

    /// dump($input, $inline, $indent)
    pub fn dump(&self, input: &Value, inline: i32) -> String {
        self.do_dump(input, inline, 0, 0)
    }

    fn do_dump(&self, input: &Value, inline: i32, indent: usize, nesting: usize) -> String {
        let mut output = String::new();
        let prefix = " ".repeat(indent);
        let map = match input {
            Value::Object(m) if inline > 0 && !m.is_empty() => m,
            _ => {
                output.push_str(&prefix);
                output.push_str(&Inline::dump(input, nesting == 0));
                return output;
            }
        };
        let as_map = Inline::is_hash(map);
        for (key, value) in map {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            let will_be_inlined = inline - 1 <= 0 || !value.is_object() || value.as_object().map(|m| m.is_empty()).unwrap_or(false);
            output.push_str(&prefix);
            if as_map {
                output.push_str(&Inline::dump_key(key));
                output.push(':');
            } else {
                output.push('-');
            }
            output.push_str(if will_be_inlined { " " } else { "\n" });
            output.push_str(&self.do_dump(value, inline - 1, if will_be_inlined { 0 } else { indent + self.indentation }, nesting + 1));
            if will_be_inlined {
                output.push('\n');
            }
        }
        output
    }
}

/// `Symfony\Component\Yaml\Inline`: inline (flow) YAML dumping of scalars, lists and maps.
pub struct Inline;

impl Inline {
    /// isHash(): anything but keys 0, 1, 2, … in order
    pub fn is_hash(m: &Map<String, Value>) -> bool {
        m.keys().enumerate().any(|(i, k)| *k != i.to_string())
    }

    /// Inline::dump() of an array key (a canonical integer string is a PHP int)
    pub fn dump_key(key: &str) -> String {
        if is_int_key(key) {
            return key.to_string();
        }
        Inline::dump_string(key)
    }

    /// Inline::dump()
    pub fn dump(value: &Value, _root: bool) -> String {
        match value {
            Value::Null => "null".into(),
            Value::Bool(true) => "true".into(),
            Value::Bool(false) => "false".into(),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    i.to_string()
                } else {
                    let f = n.as_f64().unwrap_or(0.0);
                    let s = format!("{f}");
                    if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
                }
            }
            Value::String(s) => Inline::dump_string(s),
            Value::Object(m) => Inline::dump_array(m),
            Value::Array(a) => format!("[{}]", a.iter().map(|v| Inline::dump(v, false)).collect::<Vec<_>>().join(", ")),
        }
    }

    /// dumpArray(): `[a, b]` for lists, `{ k: v }` for hashes
    fn dump_array(m: &Map<String, Value>) -> String {
        if !m.is_empty() && !Inline::is_hash(m) || m.is_empty() {
            return format!("[{}]", m.values().map(|v| Inline::dump(v, false)).collect::<Vec<_>>().join(", "));
        }
        format!("{{ {} }}", m.iter().map(|(k, v)| format!("{}: {}", Inline::dump_key(k), Inline::dump(v, false))).collect::<Vec<_>>().join(", "))
    }

    fn dump_string(value: &str) -> String {
        if is_numeric(value) && !value.contains(['\x0c', '\n', '\r', '\t', '\x0b']) {
            return format!("'{value}'");
        }
        if value.is_empty() {
            return "''".into();
        }
        if is_binary_string(value) {
            return format!("!!binary {}", base64(value.as_bytes()));
        }
        if Escaper::requires_double_quoting(value) {
            return Escaper::escape_with_double_quotes(value);
        }
        if Escaper::requires_single_quoting(value) {
            let single = Escaper::escape_with_single_quotes(value);
            if !value.contains('\'') {
                return single;
            }
            let double = Escaper::escape_with_double_quotes(value);
            return if double.len() < single.len() { double } else { single };
        }
        let number = regex::Regex::new(r"^[+-]?[0-9][0-9_]*(\.[0-9_]+)?$").unwrap();
        let octal = regex::Regex::new(r"^[+-]?0o[0-7_]+$").unwrap();
        let hex = regex::Regex::new(r"^0x[0-9a-fA-F_]+$").unwrap();
        let timestamp = regex::Regex::new(
            r"^[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?(?:(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)?$",
        )
        .unwrap();
        if number.is_match(value) || octal.is_match(value) || hex.is_match(value) || timestamp.is_match(value) {
            return Escaper::escape_with_single_quotes(value);
        }
        value.to_string()
    }
}

/// PHP is_numeric() of a string
pub fn is_numeric(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']).trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - ds;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - fs;
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let es = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > es {
            i = j;
        }
    }
    i == b.len()
}

/// Inline::isBinaryString(): a control character other than \0, \a…\r, \e
fn is_binary_string(s: &str) -> bool {
    s.bytes().any(|b| matches!(b, 0x01..=0x06 | 0x0e..=0x1a | 0x1c..=0x1f))
}

fn base64(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `Symfony\Component\Yaml\Escaper`: decides on and applies YAML string quoting.
pub struct Escaper;

impl Escaper {
    /// requiresDoubleQuoting(): control characters, DEL, NEL, NBSP, LS, PS
    pub fn requires_double_quoting(value: &str) -> bool {
        value.chars().any(|c| matches!(c, '\x00'..='\x1f' | '\x7f' | '\u{85}' | '\u{a0}' | '\u{2028}' | '\u{2029}'))
    }

    /// escapeWithDoubleQuotes(): str_replace with the ESCAPEES / ESCAPED lists, in order
    pub fn escape_with_double_quotes(value: &str) -> String {
        let mut s = value.replace('\\', "\\\\");
        s = s.replace("\\\\", "\\\"").replace("\\\"", "\\\\").replace('"', "\\\"");
        // the three steps above turn every \ into \\ and leave \" pairs as \\\"
        let table: [(&str, &str); 37] = [
            ("\x00", "\\0"), ("\x01", "\\x01"), ("\x02", "\\x02"), ("\x03", "\\x03"), ("\x04", "\\x04"), ("\x05", "\\x05"), ("\x06", "\\x06"), ("\x07", "\\a"),
            ("\x08", "\\b"), ("\x09", "\\t"), ("\x0a", "\\n"), ("\x0b", "\\v"), ("\x0c", "\\f"), ("\x0d", "\\r"), ("\x0e", "\\x0e"), ("\x0f", "\\x0f"),
            ("\x10", "\\x10"), ("\x11", "\\x11"), ("\x12", "\\x12"), ("\x13", "\\x13"), ("\x14", "\\x14"), ("\x15", "\\x15"), ("\x16", "\\x16"), ("\x17", "\\x17"),
            ("\x18", "\\x18"), ("\x19", "\\x19"), ("\x1a", "\\x1a"), ("\x1b", "\\e"), ("\x1c", "\\x1c"), ("\x1d", "\\x1d"), ("\x1e", "\\x1e"), ("\x1f", "\\x1f"),
            ("\x7f", "\\x7f"), ("\u{85}", "\\N"), ("\u{a0}", "\\_"), ("\u{2028}", "\\L"), ("\u{2029}", "\\P"),
        ];
        for (from, to) in table {
            s = s.replace(from, to);
        }
        format!("\"{s}\"")
    }

    /// requiresSingleQuoting()
    pub fn requires_single_quoting(value: &str) -> bool {
        let lower = value.to_lowercase();
        if ["null", "~", "true", "false", "y", "n", "yes", "no", "on", "off", ".inf", ".nan", "..."].contains(&lower.as_str()) {
            return true;
        }
        if value.chars().any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | ':' | '{' | '}' | '[' | ']' | ',' | '&' | '*' | '#' | '?')) {
            return true;
        }
        match value.chars().next() {
            Some(c) => matches!(c, '-' | '?' | '|' | '<' | '>' | '=' | '!' | '%' | '@' | '`' | '\u{feff}') || is_zs(c),
            None => false,
        }
    }

    /// `escapeWithSingleQuotes()`: wraps in single quotes, doubling embedded `'`.
    pub fn escape_with_single_quotes(value: &str) -> String {
        format!("'{}'", value.replace('\'', "''"))
    }
}

/// Unicode category Zs (space separators)
fn is_zs(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings() {
        assert_eq!(Inline::dump_string("Hello"), "Hello");
        assert_eq!(Inline::dump_string("Hello world"), "'Hello world'");
        assert_eq!(Inline::dump_string("It's"), "\"It's\"");
        assert_eq!(Inline::dump_string("It's a 'b'"), "\"It's a 'b'\"");
        assert_eq!(Inline::dump_string("123"), "'123'");
        assert_eq!(Inline::dump_string("a\nb"), "\"a\\nb\"");
        assert_eq!(Inline::dump_string("say \"x\" now"), "'say \"x\" now'");
        assert_eq!(Inline::dump_string("{count} items"), "'{count} items'");
        assert_eq!(Inline::dump_string("Yes"), "'Yes'");
        assert_eq!(Inline::dump_string("Files"), "Files");
        assert_eq!(Inline::dump_key("SilverStripe\\Admin\\LeftAndMain"), "SilverStripe\\Admin\\LeftAndMain");
        assert_eq!(Escaper::escape_with_double_quotes("a\\b\"c"), "\"a\\\\b\\\"c\"");
    }

    #[test]
    fn nested() {
        let v = serde_json::json!({"en": {"A": {"B": "x", "P": {"one": "1", "other": "{count} y"}}}});
        assert_eq!(Dumper::new(2).dump(&v, 99), "en:\n  A:\n    B: x\n    P:\n      one: '1'\n      other: '{count} y'\n");
    }
}
