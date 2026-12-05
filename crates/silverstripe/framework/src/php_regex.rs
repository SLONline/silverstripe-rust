//! PHP's PCRE functions over the regex crate: a pattern with delimiters and flags
//! (`/…/u`) as a Rust regex, and a preg_replace() replacement string.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use regex::Regex;

/// The pattern of a PCRE regex with delimiters and flags. Without `u` PCRE works on bytes with
/// ASCII classes (`\s`, `\d`, `\w`, `\b`); with `u` PHP also sets UCP, which is what the regex
/// crate does by default.
pub fn php_regex_source(pattern: &str) -> Option<String> {
    let delim = pattern.chars().next()?;
    if delim.is_alphanumeric() || delim == '\\' || delim.is_whitespace() {
        return None;
    }
    let close = match delim {
        '(' => ')',
        '{' => '}',
        '[' => ']',
        '<' => '>',
        c => c,
    };
    let end = pattern.rfind(close).filter(|e| *e > 0)?;
    let body = &pattern[delim.len_utf8()..end];
    let flags = &pattern[end + close.len_utf8()..];
    let unicode = flags.contains('u');
    let mut out = String::new();
    let inline: String = flags.chars().filter(|f| "imsx".contains(*f)).collect();
    if flags.contains('U') {
        out.push_str("(?U)");
    }
    if !inline.is_empty() {
        out.push_str(&format!("(?{inline})"));
    }
    let mut chars = body.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(n) = chars.next() else { break };
                match n {
                    // an escaped delimiter is the character itself
                    n if n == delim || n == close => {
                        if "\\.+*?()|[]{}^$#&-~".contains(n) {
                            out.push('\\');
                        }
                        out.push(n);
                    }
                    's' | 'S' | 'd' | 'D' | 'w' | 'W' if !unicode => {
                        let class = match n.to_ascii_lowercase() {
                            's' => r"\t\n\x0B\x0C\r ",
                            'd' => "0-9",
                            _ => "A-Za-z0-9_",
                        };
                        let negated = n.is_uppercase();
                        match (in_class, negated) {
                            (true, false) => out.push_str(class),
                            (true, true) => out.push_str(&format!("[^{class}]")),
                            (false, false) => out.push_str(&format!("[{class}]")),
                            (false, true) => out.push_str(&format!("[^{class}]")),
                        }
                    }
                    'b' | 'B' if !unicode && !in_class => out.push_str(&format!("(?-u:\\{n})")),
                    n => {
                        out.push('\\');
                        out.push(n);
                    }
                }
            }
            '[' if !in_class => {
                in_class = true;
                out.push('[');
                if chars.peek() == Some(&'^') {
                    out.push(chars.next().unwrap());
                }
                // a leading `]` is a literal
                if chars.peek() == Some(&']') {
                    chars.next();
                    out.push_str(r"\]");
                }
            }
            ']' if in_class => {
                in_class = false;
                out.push(']');
            }
            // a literal `[` in a class (the regex crate would read a nested class)
            '[' => out.push_str(r"\["),
            c => out.push(c),
        }
    }
    Some(out)
}

/// The compiled regex of a PCRE pattern (cached), None when it does not compile
pub fn php_regex(pattern: &str) -> Option<Regex> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(r) = cache.lock().unwrap().get(pattern) {
        return r.clone();
    }
    let re = php_regex_source(pattern).and_then(|s| Regex::new(&s).ok());
    cache.lock().unwrap().insert(pattern.to_string(), re.clone());
    re
}

/// A preg_replace() replacement (`$1`, `${1}`, `\1`) as a regex crate replacement
pub fn php_replacement(replacement: &str) -> String {
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' | '$' if chars.peek().is_some_and(|n| n.is_ascii_digit()) => {
                let mut n = String::new();
                while n.len() < 2 && chars.peek().is_some_and(|d| d.is_ascii_digit()) {
                    n.push(chars.next().unwrap());
                }
                out.push_str(&format!("${{{n}}}"));
            }
            '$' if chars.peek() == Some(&'{') => {
                let mut n = String::new();
                chars.next();
                while let Some(d) = chars.next() {
                    if d == '}' {
                        break;
                    }
                    n.push(d);
                }
                out.push_str(&format!("${{{n}}}"));
            }
            '$' => out.push_str("$$"),
            '\\' if chars.peek() == Some(&'\\') => {
                chars.next();
                out.push('\\');
            }
            c => out.push(c),
        }
    }
    out
}

/// preg_replace($pattern, $replacement, $subject); a pattern that does not compile leaves the
/// subject as it is (PHP returns null with a warning)
pub fn preg_replace(pattern: &str, replacement: &str, subject: &str) -> String {
    match php_regex(pattern) {
        Some(re) => re.replace_all(subject, php_replacement(replacement).as_str()).into_owned(),
        None => subject.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_patterns() {
        assert_eq!(preg_replace("/\\s/", "-", "a\u{a0}b c"), "a\u{a0}b-c");
        assert_eq!(preg_replace("/\\s/u", "-", "a\u{a0}b c"), "a-b-c");
        assert_eq!(preg_replace("/[\\/\\?=#:]+/u", "-", "a/b?c"), "a-b-c");
        assert_eq!(preg_replace("/[\\-]{2,}/u", "-", "a---b"), "a-b");
        assert_eq!(preg_replace("/^[-_\\.]+/", "", "._-a"), "a");
        assert_eq!(preg_replace("/(a)(b)/", "$2\\1", "ab"), "ba");
        assert_eq!(preg_replace("#x#i", "$", "aXb"), "a$b");
    }
}
