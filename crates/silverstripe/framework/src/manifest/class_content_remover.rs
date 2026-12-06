//! `SilverStripe\Core\Manifest\ClassContentRemover` – the contents of a PHP file without its class
//! bodies (everything deeper than `$cutOffDepth` braces after the first class / interface / trait /
//! enum keyword), so the manifest parser only sees the declarations.
//!
//! php_strip_whitespace() and token_get_all() are emulated by a small tokenizer: comments go,
//! whitespace runs become one space, heredocs end with a newline. Strings are single tokens (PHP
//! splits interpolated strings, whose `{$…}` braces are balanced).

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    InlineHtml,
    OpenTag,
    CloseTag,
    Whitespace,
    Comment,
    EndHeredoc,
    /// T_CLASS / T_INTERFACE / T_TRAIT / T_ENUM
    Declaration,
    Other,
}

/// token_get_all() as (kind, text)
fn tokens(src: &str) -> Vec<(Kind, &str)> {
    let b = src.as_bytes();
    let mut out: Vec<(Kind, &str)> = vec![];
    let mut i = 0;
    let mut in_php = false;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    while i < b.len() {
        let s = i;
        if !in_php {
            // inline HTML up to the open tag
            let lower = src[i..].to_ascii_lowercase();
            match (lower.find("<?php"), lower.find("<?=")) {
                (p, e) if p.is_some() || e.is_some() => {
                    let p = p.unwrap_or(usize::MAX).min(e.unwrap_or(usize::MAX));
                    if p > 0 {
                        out.push((Kind::InlineHtml, &src[i..i + p]));
                    }
                    i += p;
                    let s = i;
                    if lower[p..].starts_with("<?php") {
                        i += 5;
                        // the open tag takes one whitespace character (a newline counts \r\n)
                        if src[i..].starts_with("\r\n") {
                            i += 2;
                        } else if i < b.len() && b[i].is_ascii_whitespace() {
                            i += 1;
                        }
                    } else {
                        i += 3;
                    }
                    out.push((Kind::OpenTag, &src[s..i]));
                    in_php = true;
                }
                _ => {
                    out.push((Kind::InlineHtml, &src[i..]));
                    i = b.len();
                }
            }
            continue;
        }
        let c = b[i];
        if c.is_ascii_whitespace() {
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((Kind::Whitespace, &src[s..i]));
        } else if c == b'?' && b.get(i + 1) == Some(&b'>') {
            i += 2;
            if src[i..].starts_with("\r\n") {
                i += 2;
            } else if b.get(i) == Some(&b'\n') {
                i += 1;
            }
            out.push((Kind::CloseTag, &src[s..i]));
            in_php = false;
        } else if (c == b'#' && b.get(i + 1) != Some(&b'[')) || (c == b'/' && b.get(i + 1) == Some(&b'/')) {
            while i < b.len() && b[i] != b'\n' && !(b[i] == b'?' && b.get(i + 1) == Some(&b'>')) {
                i += 1;
            }
            out.push((Kind::Comment, &src[s..i]));
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i = src[i + 2..].find("*/").map(|p| i + 2 + p + 2).unwrap_or(b.len());
            out.push((Kind::Comment, &src[s..i]));
        } else if c == b'\'' || c == b'"' || c == b'`' {
            i += 1;
            while i < b.len() && b[i] != c {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            out.push((Kind::Other, &src[s..i]));
        } else if src[i..].starts_with("<<<") {
            // heredoc / nowdoc: the body, then the closing label (T_END_HEREDOC)
            let rest = &src[i + 3..];
            let line_end = rest.find('\n').unwrap_or(rest.len());
            let label = rest[..line_end].trim().trim_matches(|c| c == '\'' || c == '"').to_string();
            let mut j = i + 3 + line_end + 1;
            let mut end = (b.len(), b.len());
            while j < b.len() {
                let le = src[j..].find('\n').map(|p| j + p).unwrap_or(b.len());
                let line = &src[j..le];
                let trimmed = line.trim_start();
                if trimmed.starts_with(&label) && !trimmed[label.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                    let at = j + (line.len() - trimmed.len());
                    end = (at, at + label.len());
                    break;
                }
                j = le + 1;
            }
            out.push((Kind::Other, &src[s..end.0]));
            out.push((Kind::EndHeredoc, &src[end.0..end.1]));
            i = end.1;
        } else if ident(c) || c == b'\\' {
            while i < b.len() && (ident(b[i]) || b[i] == b'\\') {
                i += 1;
            }
            let word = &src[s..i];
            let lower = word.to_ascii_lowercase();
            // a property name after -> is T_STRING
            let after_arrow = out.iter().rev().find(|(k, _)| !matches!(k, Kind::Whitespace | Kind::Comment)).is_some_and(|(_, t)| *t == "->" || *t == "?->");
            let declaration = !after_arrow
                && match lower.as_str() {
                    "class" | "interface" | "trait" => true,
                    // T_ENUM: `enum` + whitespace + a name that is not extends / implements
                    "enum" => {
                        let rest = &src[i..];
                        let name = rest.trim_start();
                        rest.len() > name.len()
                            && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii())
                            && !name.to_ascii_lowercase().starts_with("extends")
                            && !name.to_ascii_lowercase().starts_with("implements")
                    }
                    _ => false,
                };
            out.push((if declaration { Kind::Declaration } else { Kind::Other }, word));
        } else if c == b'$' {
            i += 1;
            while i < b.len() && ident(b[i]) {
                i += 1;
            }
            out.push((Kind::Other, &src[s..i]));
        } else if src[i..].starts_with("?->") {
            i += 3;
            out.push((Kind::Other, &src[s..i]));
        } else if src[i..].starts_with("->") || src[i..].starts_with("::") {
            i += 2;
            out.push((Kind::Other, &src[s..i]));
        } else {
            // one character (multi-character operators concatenate to the same text)
            i += src[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            out.push((Kind::Other, &src[s..i]));
        }
    }
    out
}

/// php_strip_whitespace(): without comments, whitespace runs as one space
pub fn php_strip_whitespace(src: &str) -> String {
    let toks = tokens(src);
    let mut out = String::with_capacity(src.len());
    let mut prev_space = false;
    let mut k = 0;
    while k < toks.len() {
        let (kind, text) = toks[k];
        k += 1;
        match kind {
            Kind::Whitespace => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            Kind::Comment => continue,
            Kind::EndHeredoc => {
                out.push_str(text);
                // read the following token, either newline or ;
                if let Some((next_kind, next_text)) = toks.get(k) {
                    if *next_kind != Kind::Whitespace {
                        out.push_str(next_text);
                    }
                    k += 1;
                }
                out.push('\n');
                prev_space = true;
                continue;
            }
            _ => out.push_str(text),
        }
        prev_space = false;
    }
    out
}

/// `ClassContentRemover`: strips class bodies from PHP source.
pub struct ClassContentRemover;

impl ClassContentRemover {
    /// remove_class_content($filePath, $cutOffDepth = 1): the bytes of the file (PHP strings are
    /// bytes; they go through the tokenizer as Latin-1 characters and come back unchanged)
    pub fn remove_class_content(file_path: &Path, cut_off_depth: i64) -> Vec<u8> {
        let latin1: String = std::fs::read(file_path).unwrap_or_default().into_iter().map(char::from).collect();
        // Use PHP's built in method to strip comments and whitespace
        let contents = php_strip_whitespace(&latin1);
        Self::remove_from(&contents, cut_off_depth).chars().map(|c| c as u32 as u8).collect()
    }

    /// The same for stripped contents
    pub fn remove_from(contents: &str, cut_off_depth: i64) -> String {
        let php_trim = |s: &str| s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B')).to_string();
        if php_trim(contents).is_empty() {
            return contents.to_string();
        }
        // preg_match('/\b(?:class|interface|trait|enum)/i')
        let lower = contents.to_ascii_lowercase();
        let has_keyword = ["class", "interface", "trait", "enum"].iter().any(|k| {
            lower.match_indices(k).any(|(p, _)| p == 0 || !lower.as_bytes()[p - 1].is_ascii_alphanumeric() && lower.as_bytes()[p - 1] != b'_')
        });
        if !has_keyword {
            return String::new();
        }
        let mut clean = String::new();
        let mut depth = 0i64;
        let mut start_counting = false;
        // iterate over all the tokens and only store the tokens that are outside $cutOffDepth
        for (kind, text) in tokens(contents) {
            // only count if we see a class/interface/trait keyword
            if !start_counting && kind == Kind::Declaration {
                start_counting = true;
            }
            // use curly braces as a sign of depth
            if text == "{" {
                if depth < cut_off_depth {
                    clean.push_str(text);
                }
                if start_counting {
                    depth += 1;
                }
            } else if text == "}" {
                if start_counting {
                    depth -= 1;
                    // stop counting if we've just come out of the declaration
                    if depth <= 0 {
                        start_counting = false;
                    }
                }
                if depth < cut_off_depth {
                    clean.push_str(text);
                }
            } else if depth < cut_off_depth {
                clean.push_str(text);
            }
        }
        php_trim(&clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_bodies_like_php() {
        let src = "<?php\n// c\nnamespace A;\n/** doc */\nclass B extends C {\n    public function f() { return \"x{\"; }\n}\n$y = 1;\n";
        let stripped = php_strip_whitespace(src);
        assert_eq!(stripped, "<?php\n namespace A; class B extends C { public function f() { return \"x{\"; } } $y = 1; ");
        assert_eq!(ClassContentRemover::remove_from(&stripped, 1), "<?php\n namespace A; class B extends C {} $y = 1;");
        assert_eq!(ClassContentRemover::remove_from("<?php\n echo 1;", 1), "");
    }
}

#[cfg(test)]
mod php_tests {
    /// CCR_LIST=<file list> CCR_OUT=<dir>: remove_class_content() of every file, for a diff with PHP
    #[test]
    fn dump_for_php_compare() {
        let (Ok(list), Ok(out)) = (std::env::var("CCR_LIST"), std::env::var("CCR_OUT")) else { return };
        for (i, f) in std::fs::read_to_string(list).unwrap().lines().enumerate() {
            let r = super::ClassContentRemover::remove_class_content(std::path::Path::new(f), 1);
            std::fs::write(format!("{out}/{i}.txt"), r).unwrap();
        }
    }
}
