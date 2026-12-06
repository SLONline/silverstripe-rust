//! M1\Env\Parser (m1/env, used by EnvironmentLoader): `.env` lines into typed values – quoted
//! strings with escapes, booleans (true/false/yes/no), numbers, null, `export` and `${VAR}`
//! substitution with `${VAR:-default}` / `${VAR:=default}` parameter expansion.

use std::sync::OnceLock;

use regex::Regex;

use crate::php_ops::{float_cast_str, numeric_str};
use crate::php_serialize::PhpValue;

/// M1\Env\Exception\ParseException
#[derive(Debug, Clone, PartialEq)]
pub struct ParseException {
    /// The error message.
    pub message: String,
    /// The line of the `.env` file the error is on.
    pub line: usize,
}

/// `M1\Env\Parser`: parses the content of a `.env` file.
pub struct Parser {
    /// the parsed variables in file order
    pub lines: Vec<(String, PhpValue)>,
    line_num: usize,
}

type R<T> = Result<T, ParseException>;

impl Parser {
    /// Parser::parse()
    pub fn parse(content: &str) -> R<Vec<(String, PhpValue)>> {
        let mut p = Parser { lines: vec![], line_num: 0 };
        let content = content.replace("\r\n", "\n").replace("\n\r", "\n").replace('\r', "\n");
        for raw in content.split('\n').filter(|l| !l.is_empty()) {
            p.line_num += 1;
            let line = php_trim(raw);
            if line.starts_with('#') || line.is_empty() || line == "0" {
                continue;
            }
            p.parse_line(raw)?;
        }
        Ok(p.lines)
    }

    fn err<T>(&self, message: impl Into<String>) -> R<T> {
        Err(ParseException { message: message.into(), line: self.line_num })
    }

    fn get(&self, key: &str) -> Option<&PhpValue> {
        self.lines.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn set(&mut self, key: &str, v: PhpValue) {
        match self.lines.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = v,
            None => self.lines.push((key.to_string(), v)),
        }
    }

    fn parse_line(&mut self, raw: &str) -> R<()> {
        let line = self.parse_export(raw)?;
        let Some((key, value)) = line.split_once('=') else {
            return self.err("You must have a key = value");
        };
        let key = php_trim(key);
        // KeyParser::parse()
        if key.starts_with('#') {
            return Ok(());
        }
        let stripped = key.replace('_', "");
        if stripped.is_empty() || !stripped.bytes().all(|b| b.is_ascii_alphanumeric()) || key.as_bytes()[0].is_ascii_digit() {
            return self.err(format!("Key can only contain alphanumeric and underscores and can not start with a number: {key}"));
        }
        let v = self.parse_value(value)?;
        self.set(key, v);
        Ok(())
    }

    fn parse_export(&self, raw: &str) -> R<String> {
        let line = php_trim(raw);
        if line.starts_with("export") {
            let rest = raw.split_once("export").map(|(_, r)| r).unwrap_or("");
            if rest.is_empty() || rest == "0" {
                return self.err("You must have a export key = value");
            }
            return Ok(php_trim(rest).to_string());
        }
        Ok(line.to_string())
    }

    /// ValueParser::parse()
    fn parse_value(&mut self, value: &str) -> R<PhpValue> {
        let value = php_trim(value);
        if value.starts_with('#') {
            return Ok(PhpValue::Null);
        }
        if value.starts_with('\'') || value.starts_with('"') {
            return self.parse_string(value);
        }
        let stripped = strip_comments(value);
        let lower = stripped.to_lowercase();
        if ["true", "false", "yes", "no"].contains(&lower.as_str()) {
            return Ok(PhpValue::Bool(lower == "true" || lower == "yes"));
        }
        if numeric_str(&stripped).is_some() {
            return Ok(if stripped.contains('.') {
                PhpValue::Float(float_cast_str(&stripped))
            } else {
                PhpValue::Int(float_cast_str(&stripped) as i64)
            });
        }
        if stripped == "null" {
            return Ok(PhpValue::Null);
        }
        if stripped.is_empty() {
            return Ok(PhpValue::Null);
        }
        self.parse_variables(&stripped, false)
    }

    fn parse_string(&mut self, value: &str) -> R<PhpValue> {
        static DOUBLE: OnceLock<Regex> = OnceLock::new();
        static SINGLE: OnceLock<Regex> = OnceLock::new();
        let single = value.starts_with('\'');
        let re = if single {
            SINGLE.get_or_init(|| Regex::new(r"'(?:[^'\\]*(?:\\.)?)*'").unwrap())
        } else {
            DOUBLE.get_or_init(|| Regex::new(r#""(?:[^"\\]*(?:\\.)?)*""#).unwrap())
        };
        let Some(m) = re.find(value) else {
            return self.err(format!("Missing end {} quote", if single { '\'' } else { '"' }));
        };
        let m = m.as_str();
        let inner = if m.is_empty() { "" } else { &m[1..m.len() - 1] };
        let inner = inner.replace("\\n", "\n").replace("\\\"", "\"").replace("\\'", "'").replace("\\t", "\t");
        if single {
            return Ok(PhpValue::Str(inner));
        }
        self.parse_variables(&inner, true)
    }

    /// VariableParser::parse()
    fn parse_variables(&mut self, value: &str, quoted: bool) -> R<PhpValue> {
        static VAR: OnceLock<Regex> = OnceLock::new();
        let re = VAR.get_or_init(|| Regex::new(r"\$\{(.*?)\}").unwrap());
        let matches: Vec<(String, String)> = re.captures_iter(value).map(|c| (c[0].to_string(), c[1].to_string())).collect();
        if matches.is_empty() {
            return Ok(PhpValue::Str(value.to_string()));
        }
        let count = matches.len();
        // isVariableClone(): the whole unquoted value is one variable – its typed value is kept
        if count == 1 && value == matches[0].0 && !quoted {
            return self.fetch_variable(value, &matches[0].1, count, quoted);
        }
        // doReplacements(): strtr() with the string forms
        let mut reps: Vec<(String, String)> = vec![];
        for (whole, name) in &matches {
            let r = self.fetch_variable(value, name, count, quoted)?;
            if let Some(e) = reps.iter_mut().find(|(k, _)| k == whole) {
                e.1 = r.to_php_string();
            } else {
                reps.push((whole.clone(), r.to_php_string()));
            }
        }
        Ok(PhpValue::Str(strtr(value, &reps)))
    }

    fn fetch_variable(&mut self, value: &str, name: &str, count: usize, quoted: bool) -> R<PhpValue> {
        let replacement = if name.contains('-') || name.contains('=') {
            self.fetch_parameter_expansion(name)?
        } else if let Some(v) = self.get(name) {
            v.clone()
        } else {
            let _ = value;
            return self.err(format!("Variable has not been defined: {name}"));
        };
        // isBoolInString()
        if let PhpValue::Bool(b) = replacement {
            if quoted || count >= 2 {
                return Ok(PhpValue::Str(if b { "true" } else { "false" }.into()));
            }
        }
        Ok(replacement)
    }

    fn fetch_parameter_expansion(&mut self, name: &str) -> R<PhpValue> {
        let assign = name.contains('=');
        let symbol = if assign { "=" } else { "-" };
        let pos = name.find(symbol).unwrap_or(0);
        // substr($name, $pos - 1, 1): the last character when the symbol comes first
        let before = if pos == 0 { name.chars().last() } else { name[..pos].chars().last() };
        let check_empty = before == Some(':');
        let symbol = if check_empty { format!(":{symbol}") } else { symbol.to_string() };
        let Some((variable, default)) = name.split_once(symbol.as_str()) else {
            return self.err("You must have valid parameter expansion syntax, eg. ${parameter:=word}");
        };
        if default.is_empty() || default == "0" {
            return self.err("You must have valid parameter expansion syntax, eg. ${parameter:=word}");
        }
        let (variable, default) = (php_trim(variable).to_string(), php_trim(default).to_string());
        let current = self.get(&variable).cloned();
        let empty = check_empty && !current.as_ref().is_some_and(|v| v.truthy());
        if let Some(v) = current.filter(|_| !empty) {
            return Ok(v);
        }
        let default = self.parse_value(&default)?;
        if assign && empty {
            self.set(&variable, default.clone());
        }
        Ok(default)
    }
}

/// StringHelper::stripComments(): everything from " #"
fn strip_comments(v: &str) -> String {
    php_trim(v.split_once(" #").map(|(a, _)| a).unwrap_or(v)).to_string()
}

fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// strtr() with an array: the longest match first, replaced text is not scanned again
fn strtr(s: &str, reps: &[(String, String)]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let best = reps.iter().filter(|(k, _)| !k.is_empty() && s[i..].starts_with(k.as_str())).max_by_key(|(k, _)| k.len());
        match best {
            Some((k, v)) => {
                out.push_str(v);
                i += k.len();
            }
            None => {
                let c = s[i..].chars().next().unwrap();
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_parser_like_m1() {
        let src = "# c\nA=1\nexport B = \"x ${A} \\\"q\\\"\" # c\nC=yes\nD=${C}\nE=\"${C}\"\nF='lit ${A}'\nG=null\nH=${MISSING:-def}\nI=${J:=set}\nK=${K2:=v}\nL=1.5\nM=\nN=plain text # comment";
        let v = Parser::parse(src).unwrap();
        let get = |k: &str| v.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(get("A"), Some(PhpValue::Int(1)));
        assert_eq!(get("B"), Some(PhpValue::str("x 1 \"q\"")));
        assert_eq!(get("C"), Some(PhpValue::Bool(true)));
        assert_eq!(get("D"), Some(PhpValue::Bool(true)));
        assert_eq!(get("E"), Some(PhpValue::str("true")));
        assert_eq!(get("F"), Some(PhpValue::str("lit ${A}")));
        assert_eq!(get("G"), Some(PhpValue::Null));
        assert_eq!(get("H"), Some(PhpValue::str("def")));
        assert_eq!(get("I"), Some(PhpValue::str("set")));
        assert_eq!(get("J"), Some(PhpValue::str("set")));
        let order: Vec<&str> = v.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(order, ["A", "B", "C", "D", "E", "F", "G", "H", "J", "I", "K2", "K", "L", "M", "N"]);
        assert_eq!(get("L"), Some(PhpValue::Float(1.5)));
        assert_eq!(get("M"), Some(PhpValue::Null));
        assert_eq!(get("N"), Some(PhpValue::str("plain text")));
        assert!(Parser::parse("1A=x").is_err());
        assert!(Parser::parse("A=${NOPE}").is_err());
        assert!(Parser::parse("A=\"open").is_err());
    }
}
