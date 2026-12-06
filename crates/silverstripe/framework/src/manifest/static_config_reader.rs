//! What PrivateStaticTransformer reads through PHP reflection: the `private static` properties of
//! the manifest's classes (their own and those of the traits they use), with their doc comments,
//! and the constant expressions of their defaults evaluated the way PHP evaluates them (class
//! constants through parents, interfaces and traits, `X::class`, global constants, operators).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::path::{Path, PathBuf};

use ::config::value::{ConfigValue, Key, PhpArray};

use super::manifest_file_finder::ManifestFileFinder;

// ---------------------------------------------------------------------------------------------
// Lexer

#[derive(Debug, PartialEq, Clone)]
enum Tok {
    Name(String),
    Var(String),
    Str(String),
    Int(i64),
    Float(f64),
    Doc(String),
    Op(&'static str),
    Punct(char),
}

const OPS: [&str; 22] = [
    "...", "<=>", "**", "=>", "::", "->", "??", "<<", ">>", "==", "!=", "<=", ">=", "&&", "||", "?->", ".=", "+=", "-=", "*=", "/=", "|=",
];

fn lex(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let mut out = vec![];
    let mut i = match src.find("<?php") {
        Some(p) => p + 5,
        None => return out,
    };
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'?' && b.get(i + 1) == Some(&b'>') {
            match src[i..].find("<?php") {
                Some(p) => i += p + 5,
                None => break,
            }
        } else if c == b'#' && b.get(i + 1) == Some(&b'[') {
            // attribute
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    b'\'' | b'"' => {
                        i = read_string(src, i).1;
                        continue;
                    }
                    _ => {}
                }
                i += 1;
            }
        } else if c == b'#' || (c == b'/' && b.get(i + 1) == Some(&b'/')) {
            while i < b.len() && b[i] != b'\n' {
                if b[i] == b'?' && b.get(i + 1) == Some(&b'>') {
                    break;
                }
                i += 1;
            }
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let end = src[i + 2..].find("*/").map(|p| i + 2 + p + 2).unwrap_or(b.len());
            if b.get(i + 2) == Some(&b'*') && end > i + 4 {
                out.push(Tok::Doc(src[i..end].to_string()));
            }
            i = end;
        } else if c == b'\'' || c == b'"' || c == b'`' {
            let (s, e) = read_string(src, i);
            out.push(Tok::Str(s));
            i = e;
        } else if c == b'<' && src[i..].starts_with("<<<") {
            let (s, e) = read_heredoc(src, i);
            out.push(Tok::Str(s));
            i = e;
        } else if c == b'$' && b.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || *n == b'_' || *n >= 0x80) {
            i += 1;
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Tok::Var(src[s..i].to_string()));
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|n| n.is_ascii_digit())) {
            let s = i;
            if c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O')) {
                let radix = match b[i + 1] {
                    b'x' | b'X' => 16,
                    b'b' | b'B' => 2,
                    _ => 8,
                };
                i += 2;
                let ds = i;
                while i < b.len() && (b[i].is_ascii_hexdigit() || b[i] == b'_') {
                    i += 1;
                }
                let digits: String = src[ds..i].chars().filter(|c| *c != '_').collect();
                out.push(Tok::Int(i64::from_str_radix(&digits, radix).unwrap_or(0)));
                continue;
            }
            let mut is_float = false;
            while i < b.len() {
                let d = b[i];
                if d.is_ascii_digit() || d == b'_' {
                    i += 1;
                } else if d == b'.' && !is_float && b.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
                    is_float = true;
                    i += 1;
                } else if (d == b'e' || d == b'E')
                    && (b.get(i + 1).is_some_and(|n| n.is_ascii_digit())
                        || (matches!(b.get(i + 1), Some(b'+' | b'-')) && b.get(i + 2).is_some_and(|n| n.is_ascii_digit())))
                {
                    is_float = true;
                    i += 2;
                } else {
                    break;
                }
            }
            let digits: String = src[s..i].chars().filter(|c| *c != '_').collect();
            if is_float {
                out.push(Tok::Float(digits.parse().unwrap_or(0.0)));
            } else if digits.len() > 1 && digits.starts_with('0') {
                out.push(Tok::Int(i64::from_str_radix(&digits[1..], 8).unwrap_or(0)));
            } else {
                match digits.parse::<i64>() {
                    Ok(n) => out.push(Tok::Int(n)),
                    Err(_) => out.push(Tok::Float(digits.parse().unwrap_or(0.0))),
                }
            }
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80 {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'\\' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Tok::Name(src[s..i].to_string()));
        } else if let Some(op) = OPS.iter().find(|op| src[i..].starts_with(**op)) {
            out.push(Tok::Op(op));
            i += op.len();
        } else {
            out.push(Tok::Punct(c as char));
            i += 1;
        }
    }
    out
}

/// A quoted string literal and the offset after it ('…' keeps escapes but \\ and \', "…" unescaped)
fn read_string(src: &str, start: usize) -> (String, usize) {
    let b = src.as_bytes();
    let q = b[start];
    let mut i = start + 1;
    let mut out: Vec<u8> = vec![];
    while i < b.len() {
        let c = b[i];
        if c == q {
            i += 1;
            break;
        }
        if c == b'\\' && i + 1 < b.len() {
            let n = b[i + 1];
            if q == b'\'' {
                if n == b'\\' || n == b'\'' {
                    out.push(n);
                } else {
                    out.push(b'\\');
                    out.push(n);
                }
                i += 2;
                continue;
            }
            i += 1;
            match n {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'v' => out.push(11),
                b'e' => out.push(27),
                b'f' => out.push(12),
                b'0'..=b'7' => {
                    let mut v = 0u32;
                    let mut k = 0;
                    while k < 3 && i < b.len() && (b'0'..=b'7').contains(&b[i]) {
                        v = v * 8 + (b[i] - b'0') as u32;
                        i += 1;
                        k += 1;
                    }
                    out.push(v as u8);
                    continue;
                }
                b'x' if b.get(i + 1).is_some_and(|h| h.is_ascii_hexdigit()) => {
                    i += 1;
                    let mut v = 0u32;
                    let mut k = 0;
                    while k < 2 && i < b.len() && b[i].is_ascii_hexdigit() {
                        v = v * 16 + (b[i] as char).to_digit(16).unwrap();
                        i += 1;
                        k += 1;
                    }
                    out.push(v as u8);
                    continue;
                }
                b'u' if b.get(i + 1) == Some(&b'{') => {
                    let end = src[i..].find('}').map(|p| i + p).unwrap_or(b.len());
                    let cp = u32::from_str_radix(&src[i + 2..end], 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}');
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(cp.encode_utf8(&mut buf).as_bytes());
                    i = end + 1;
                    continue;
                }
                b'\\' | b'$' | b'"' => out.push(n),
                _ => {
                    out.push(b'\\');
                    out.push(n);
                }
            }
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    (String::from_utf8_lossy(&out).into_owned(), i)
}

/// A heredoc / nowdoc literal (closing marker indentation removed from every line)
fn read_heredoc(src: &str, start: usize) -> (String, usize) {
    let rest = &src[start + 3..];
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let raw = rest[..line_end].trim();
    let nowdoc = raw.starts_with('\'');
    let label = raw.trim_matches(|c| c == '\'' || c == '"').to_string();
    let body_start = start + 3 + line_end + 1;
    let mut j = body_start;
    let mut lines = vec![];
    let mut end = src.len();
    let mut indent = 0;
    while j < src.len() {
        let le = src[j..].find('\n').map(|p| j + p).unwrap_or(src.len());
        let line = &src[j..le];
        let trimmed = line.trim_start();
        if trimmed.starts_with(&label) && !trimmed[label.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
            indent = line.len() - trimmed.len();
            end = j + indent + label.len();
            break;
        }
        lines.push(line);
        j = le + 1;
    }
    let body = lines.iter().map(|l| if l.len() >= indent { &l[indent..] } else { l.trim_start() }).collect::<Vec<_>>().join("\n");
    let body = if nowdoc { body } else { read_string(&format!("\u{1}{}\u{1}", body.replace('\u{1}', "")), 0).0 };
    (body, end)
}

// ---------------------------------------------------------------------------------------------
// Declarations

/// A constant expression, evaluated later in the context of a class
#[derive(Debug, Clone)]
pub enum Expr {
    /// A literal value.
    Lit(ConfigValue),
    /// An array literal: (key, value, is spread `...`) items.
    Array(Vec<(Option<Expr>, Expr, bool)>),
    /// `X::class`
    ClassName(String),
    /// `X::NAME` (X resolved, or self/static/parent)
    ClassConst(String, String),
    /// a global constant
    Const(String),
    /// __CLASS__
    MagicClass,
    /// A unary operator (`!`, `-`, `+`, `~`) applied to an expression.
    Unary(char, Box<Expr>),
    /// A binary operator applied to two expressions.
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `cond ? then : else`; `then` is `None` for the short form `?:`.
    Ternary(Box<Expr>, Option<Box<Expr>>, Box<Expr>),
    /// `new X(...)`, closures and other values that are not config values
    Object,
}

/// A `static` property declared in a class or trait.
#[derive(Debug, Clone)]
pub struct StaticProp {
    /// Property name without `$`.
    pub name: String,
    /// Declared `private`.
    pub is_private: bool,
    /// The doc comment of the property.
    pub doc: String,
    /// Default value expression, if any.
    pub default: Option<Expr>,
}

/// A class, interface, trait or enum declaration of a PHP file.
#[derive(Debug, Clone, Default)]
pub struct ClassDecl {
    /// Fully qualified name.
    pub name: String,
    /// Lower-cased keyword: `class`, `interface`, `trait` or `enum`.
    pub kind: String,
    /// File the declaration is in.
    pub file: PathBuf,
    /// Parent class, fully qualified.
    pub parent: Option<String>,
    /// Implemented (or, for interfaces, extended) interfaces, fully qualified.
    pub interfaces: Vec<String>,
    /// Used traits, fully qualified.
    pub traits: Vec<String>,
    /// Class constants with their expressions.
    pub consts: Vec<(String, Expr)>,
    /// Enum case names.
    pub enum_cases: Vec<String>,
    /// Static properties.
    pub statics: Vec<StaticProp>,
}

struct Parser<'a> {
    t: &'a [Tok],
    i: usize,
    ns: String,
    uses: HashMap<String, String>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.t.get(self.i)
    }

    fn at(&self, k: usize) -> Option<&'a Tok> {
        self.t.get(self.i + k)
    }

    fn is_punct(&self, c: char) -> bool {
        matches!(self.peek(), Some(Tok::Punct(p)) if *p == c)
    }

    fn is_op(&self, o: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(p)) if *p == o)
    }

    fn is_name(&self, n: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(p)) if p.eq_ignore_ascii_case(n))
    }

    fn resolve(&self, name: &str) -> String {
        let lower = name.to_lowercase();
        if ["self", "static", "parent"].contains(&lower.as_str()) {
            return lower;
        }
        if let Some(n) = name.strip_prefix('\\') {
            return n.to_string();
        }
        let (first, rest) = match name.split_once('\\') {
            Some((f, r)) => (f, Some(r)),
            None => (name, None),
        };
        if let Some(n) = name.strip_prefix("namespace\\") {
            return if self.ns.is_empty() { n.to_string() } else { format!("{}\\{n}", self.ns) };
        }
        if let Some(full) = self.uses.get(&first.to_lowercase()) {
            return match rest {
                Some(r) => format!("{full}\\{r}"),
                None => full.clone(),
            };
        }
        if self.ns.is_empty() {
            name.to_string()
        } else {
            format!("{}\\{name}", self.ns)
        }
    }

    /// skips a balanced group starting at the current opening bracket
    fn skip_group(&mut self) {
        let mut depth = 0;
        while let Some(t) = self.peek() {
            match t {
                Tok::Punct('(' | '[' | '{') => depth += 1,
                Tok::Punct(')' | ']' | '}') => {
                    depth -= 1;
                    if depth <= 0 {
                        self.i += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
    }

    /// skips to the `;` ending the statement at this depth (or a closing `}` of the body)
    fn skip_statement(&mut self) {
        while let Some(t) = self.peek() {
            match t {
                Tok::Punct(';') => {
                    self.i += 1;
                    return;
                }
                Tok::Punct('(' | '[' | '{') => self.skip_group(),
                Tok::Punct('}') => return,
                _ => self.i += 1,
            }
        }
    }

    fn parse_use(&mut self) {
        // use A\B [as C], D\{E, F as G};  (use function / use const are skipped)
        self.i += 1;
        let mut skip = false;
        if self.is_name("function") || self.is_name("const") {
            skip = true;
            self.i += 1;
        }
        let mut prefix = String::new();
        let mut in_group = false;
        loop {
            match self.peek() {
                Some(Tok::Name(name)) => {
                    let full = if in_group { format!("{prefix}{name}") } else { name.clone() };
                    let full = full.trim_start_matches('\\').to_string();
                    if matches!(self.at(1), Some(Tok::Punct('{'))) {
                        prefix = full.clone();
                        if !prefix.ends_with('\\') {
                            prefix.push('\\');
                        }
                        in_group = true;
                        self.i += 2;
                        continue;
                    }
                    let mut alias = full.rsplit('\\').next().unwrap_or(&full).to_string();
                    self.i += 1;
                    if self.is_name("as") {
                        if let Some(Tok::Name(a)) = self.at(1) {
                            alias = a.clone();
                        }
                        self.i += 2;
                    }
                    if !skip {
                        self.uses.insert(alias.to_lowercase(), full);
                    }
                }
                Some(Tok::Punct(',')) => self.i += 1,
                Some(Tok::Punct('}')) => {
                    in_group = false;
                    self.i += 1;
                }
                Some(Tok::Punct(';')) => {
                    self.i += 1;
                    break;
                }
                _ => break,
            }
        }
    }

    fn parse_file(&mut self, file: &Path) -> Vec<ClassDecl> {
        let mut out = vec![];
        let mut depth = 0i32;
        let mut ns_base = 0i32;
        while let Some(t) = self.peek() {
            match t {
                Tok::Punct('{') => {
                    depth += 1;
                    self.i += 1;
                }
                Tok::Punct('}') => {
                    depth -= 1;
                    self.i += 1;
                }
                Tok::Op("::" | "->" | "?->") => self.i += 2,
                Tok::Name(n) => {
                    let lower = n.to_lowercase();
                    let prev_new = self.i > 0 && matches!(&self.t[self.i - 1], Tok::Name(p) if p.eq_ignore_ascii_case("new"));
                    if lower == "namespace" && depth == 0 && !matches!(self.at(1), Some(Tok::Punct('\\'))) {
                        match self.at(1) {
                            Some(Tok::Name(nn)) => {
                                self.ns = nn.trim_start_matches('\\').to_string();
                                self.i += 2;
                            }
                            _ => {
                                self.ns = String::new();
                                self.i += 1;
                            }
                        }
                        ns_base = if self.is_punct('{') { 1 } else { 0 };
                        if ns_base == 1 {
                            depth += 1;
                            self.i += 1;
                        } else if self.is_punct(';') {
                            self.i += 1;
                        }
                        self.uses.clear();
                    } else if lower == "use" && depth == ns_base {
                        self.parse_use();
                    } else if ["class", "trait", "interface", "enum"].contains(&lower.as_str())
                        && !prev_new
                        && matches!(self.at(1), Some(Tok::Name(_)))
                        && !(lower == "enum" && !matches!(self.at(2), Some(Tok::Punct('{' | ':')) | Some(Tok::Name(_))))
                    {
                        let Some(Tok::Name(cname)) = self.at(1) else { unreachable!() };
                        let full = if self.ns.is_empty() { cname.clone() } else { format!("{}\\{cname}", self.ns) };
                        self.i += 2;
                        let mut decl = ClassDecl { name: full, kind: lower.clone(), file: file.to_path_buf(), ..Default::default() };
                        // header: extends / implements / enum backing type
                        while let Some(t) = self.peek() {
                            match t {
                                Tok::Punct('{') => break,
                                Tok::Name(k) if k.eq_ignore_ascii_case("extends") || k.eq_ignore_ascii_case("implements") => {
                                    let is_ext = k.eq_ignore_ascii_case("extends");
                                    self.i += 1;
                                    while let Some(Tok::Name(n)) = self.peek() {
                                        if n.eq_ignore_ascii_case("implements") {
                                            break;
                                        }
                                        let r = self.resolve(n);
                                        if is_ext && lower == "class" {
                                            decl.parent = Some(r);
                                        } else {
                                            decl.interfaces.push(r);
                                        }
                                        self.i += 1;
                                        if self.is_punct(',') {
                                            self.i += 1;
                                        }
                                    }
                                }
                                _ => self.i += 1,
                            }
                        }
                        self.i += 1;
                        self.parse_body(&mut decl);
                        out.push(decl);
                    } else {
                        self.i += 1;
                    }
                }
                _ => self.i += 1,
            }
        }
        out
    }

    fn parse_body(&mut self, decl: &mut ClassDecl) {
        let mut doc = String::new();
        let mut modifiers: Vec<String> = vec![];
        while let Some(t) = self.peek() {
            match t {
                Tok::Punct('}') => {
                    self.i += 1;
                    return;
                }
                Tok::Doc(d) => {
                    doc = d.clone();
                    self.i += 1;
                }
                Tok::Punct(';') => self.i += 1,
                Tok::Name(n) => {
                    let lower = n.to_lowercase();
                    match lower.as_str() {
                        "public" | "protected" | "private" | "static" | "abstract" | "final" | "readonly" | "var" => {
                            modifiers.push(lower);
                            self.i += 1;
                        }
                        "use" => {
                            self.i += 1;
                            while let Some(Tok::Name(tn)) = self.peek() {
                                decl.traits.push(self.resolve(tn));
                                self.i += 1;
                                if self.is_punct(',') {
                                    self.i += 1;
                                }
                            }
                            if self.is_punct('{') {
                                self.skip_group();
                            } else {
                                self.skip_statement();
                            }
                            modifiers.clear();
                            doc.clear();
                        }
                        "case" => {
                            if let Some(Tok::Name(c)) = self.at(1) {
                                decl.enum_cases.push(c.clone());
                            }
                            self.skip_statement();
                            modifiers.clear();
                            doc.clear();
                        }
                        "const" => {
                            self.i += 1;
                            // optional type before the name
                            if matches!(self.at(1), Some(Tok::Name(_))) || matches!(self.at(1), Some(Tok::Punct('|' | '?'))) {
                                while !matches!(self.at(1), Some(Tok::Punct('='))) && self.peek().is_some() {
                                    self.i += 1;
                                }
                            }
                            loop {
                                let Some(Tok::Name(cn)) = self.peek() else { break };
                                let cn = cn.clone();
                                self.i += 1;
                                if !self.is_punct('=') {
                                    break;
                                }
                                self.i += 1;
                                let e = self.expr(0);
                                decl.consts.push((cn, e));
                                if self.is_punct(',') {
                                    self.i += 1;
                                } else {
                                    break;
                                }
                            }
                            self.skip_statement();
                            modifiers.clear();
                            doc.clear();
                        }
                        "function" => {
                            // to the body (or `;` of an abstract method)
                            while let Some(t) = self.peek() {
                                match t {
                                    Tok::Punct('(') => self.skip_group(),
                                    Tok::Punct('{') => {
                                        self.skip_group();
                                        break;
                                    }
                                    Tok::Punct(';') => {
                                        self.i += 1;
                                        break;
                                    }
                                    _ => self.i += 1,
                                }
                            }
                            modifiers.clear();
                            doc.clear();
                        }
                        _ => {
                            // a property type
                            self.i += 1;
                        }
                    }
                }
                Tok::Punct('?' | '|' | '&' | '(' | ')') => self.i += 1,
                Tok::Var(v) => {
                    let is_static = modifiers.iter().any(|m| m == "static");
                    let is_private = modifiers.iter().any(|m| m == "private");
                    let mut name = v.clone();
                    self.i += 1;
                    loop {
                        let default = if self.is_punct('=') {
                            self.i += 1;
                            Some(self.expr(0))
                        } else if self.is_punct('{') {
                            // property hooks
                            self.skip_group();
                            None
                        } else {
                            None
                        };
                        if is_static {
                            decl.statics.push(StaticProp { name: name.clone(), is_private, doc: doc.clone(), default });
                        }
                        if self.is_punct(',') {
                            self.i += 1;
                            if let Some(Tok::Var(v2)) = self.peek() {
                                name = v2.clone();
                                self.i += 1;
                                continue;
                            }
                        }
                        break;
                    }
                    self.skip_statement();
                    modifiers.clear();
                    doc.clear();
                }
                _ => self.i += 1,
            }
        }
    }

    // ---- expressions (precedence climbing)

    fn binop(&self) -> Option<(&'static str, u8)> {
        let op: &'static str = match self.peek()? {
            Tok::Op(o) => o,
            Tok::Punct(c) => match c {
                '.' => ".",
                '+' => "+",
                '-' => "-",
                '*' => "*",
                '/' => "/",
                '%' => "%",
                '|' => "|",
                '&' => "&",
                '^' => "^",
                '<' => "<",
                '>' => ">",
                '?' => "?",
                _ => return None,
            },
            Tok::Name(n) if n.eq_ignore_ascii_case("and") => "&&",
            Tok::Name(n) if n.eq_ignore_ascii_case("or") => "||",
            _ => return None,
        };
        let prec = match op {
            "?" => 1,
            "??" => 2,
            "||" => 3,
            "&&" => 4,
            "|" => 5,
            "^" => 6,
            "&" => 7,
            "==" | "!=" | "<=>" => 8,
            "<" | ">" | "<=" | ">=" => 9,
            "." => 10,
            "<<" | ">>" => 11,
            "+" | "-" => 12,
            "*" | "/" | "%" => 13,
            "**" => 15,
            _ => return None,
        };
        Some((op, prec))
    }

    fn expr(&mut self, min: u8) -> Expr {
        let mut lhs = self.unary();
        while let Some((op, prec)) = self.binop() {
            if prec < min {
                break;
            }
            self.i += 1;
            if op == "?" {
                let then = if self.is_punct(':') { None } else { Some(Box::new(self.expr(0))) };
                if self.is_punct(':') {
                    self.i += 1;
                }
                let els = self.expr(prec);
                lhs = Expr::Ternary(Box::new(lhs), then, Box::new(els));
                continue;
            }
            let next = if op == "**" || op == "??" { prec } else { prec + 1 };
            let rhs = self.expr(next);
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        lhs
    }

    fn unary(&mut self) -> Expr {
        match self.peek() {
            Some(Tok::Punct(c @ ('-' | '+' | '!' | '~'))) => {
                let c = *c;
                self.i += 1;
                let e = self.expr(14);
                Expr::Unary(c, Box::new(e))
            }
            Some(Tok::Punct('(')) => {
                self.i += 1;
                let e = self.expr(0);
                if self.is_punct(')') {
                    self.i += 1;
                }
                e
            }
            _ => self.primary(),
        }
    }

    fn array_items(&mut self, close: char) -> Expr {
        let mut items = vec![];
        loop {
            if self.is_punct(close) {
                self.i += 1;
                break;
            }
            if self.peek().is_none() {
                break;
            }
            if self.is_punct(',') {
                self.i += 1;
                continue;
            }
            let spread = self.is_op("...");
            if spread {
                self.i += 1;
            }
            let first = self.expr(0);
            if self.is_op("=>") {
                self.i += 1;
                let v = self.expr(0);
                items.push((Some(first), v, false));
            } else {
                items.push((None, first, spread));
            }
        }
        Expr::Array(items)
    }

    fn primary(&mut self) -> Expr {
        let Some(t) = self.peek() else { return Expr::Lit(ConfigValue::Null) };
        match t {
            Tok::Str(s) => {
                self.i += 1;
                Expr::Lit(ConfigValue::Str(s.clone()))
            }
            Tok::Int(n) => {
                self.i += 1;
                Expr::Lit(ConfigValue::Int(*n))
            }
            Tok::Float(f) => {
                self.i += 1;
                Expr::Lit(ConfigValue::Float(*f))
            }
            Tok::Punct('[') => {
                self.i += 1;
                self.array_items(']')
            }
            Tok::Name(n) => {
                let lower = n.to_lowercase();
                if lower == "array" && matches!(self.at(1), Some(Tok::Punct('('))) {
                    self.i += 2;
                    return self.array_items(')');
                }
                if lower == "new" || lower == "fn" || lower == "function" || lower == "static" && matches!(self.at(1), Some(Tok::Name(_))) {
                    self.skip_value();
                    return Expr::Object;
                }
                self.i += 1;
                if self.is_op("::") {
                    self.i += 1;
                    let class = self.resolve(n);
                    return match self.peek() {
                        Some(Tok::Name(m)) => {
                            let m = m.clone();
                            self.i += 1;
                            if m.eq_ignore_ascii_case("class") {
                                Expr::ClassName(class)
                            } else {
                                Expr::ClassConst(class, m)
                            }
                        }
                        _ => Expr::Object,
                    };
                }
                if self.is_punct('(') {
                    // a function call is not a constant expression
                    self.skip_group();
                    return Expr::Object;
                }
                match lower.as_str() {
                    "true" => Expr::Lit(ConfigValue::Bool(true)),
                    "false" => Expr::Lit(ConfigValue::Bool(false)),
                    "null" => Expr::Lit(ConfigValue::Null),
                    "__class__" => Expr::MagicClass,
                    _ => Expr::Const(n.trim_start_matches('\\').to_string()),
                }
            }
            _ => {
                self.i += 1;
                Expr::Object
            }
        }
    }

    /// skips a value that is not a constant expression (to the `,`/`;`/closing bracket around it)
    fn skip_value(&mut self) {
        while let Some(t) = self.peek() {
            match t {
                Tok::Punct(',' | ';' | ')' | ']') => return,
                Tok::Punct('(' | '[' | '{') => self.skip_group(),
                _ => self.i += 1,
            }
        }
    }
}

/// The classes, interfaces, traits and enums declared in a PHP file
pub fn parse_declarations(src: &str, file: &Path) -> Vec<ClassDecl> {
    let toks = lex(src);
    let mut p = Parser { t: &toks, i: 0, ns: String::new(), uses: HashMap::new() };
    p.parse_file(file)
}

// ---------------------------------------------------------------------------------------------
// Evaluation

/// A value of a constant expression; `Object` stands for an object (not a config value)
#[derive(Debug, Clone)]
pub enum Value {
    /// A config value.
    V(ConfigValue),
    /// An object (not representable as a config value).
    Object,
}

/// Reads class declarations and evaluates their static property defaults (PHP reflection stand-in).
#[derive(Default)]
pub struct StaticConfigReader {
    /// lower-cased name => declaration of the modules (the first one found wins)
    decls: HashMap<String, Rc<ClassDecl>>,
    /// the declarations of other classes, loaded through the composer autoloader on demand
    autoloaded: RefCell<HashMap<String, Option<Rc<ClassDecl>>>>,
    /// composer's PSR-4 prefixes and class map
    psr4: Vec<(String, Vec<PathBuf>)>,
    classmap: HashMap<String, PathBuf>,
    /// constants defined at boot (define())
    constants: HashMap<String, ConfigValue>,
    /// unresolved constants met while evaluating
    pub unresolved: RefCell<Vec<String>>,
}

impl StaticConfigReader {
    /// Every declaration in the PHP files of the project's modules
    pub fn new(base: &Path) -> StaticConfigReader {
        let mut r = StaticConfigReader::default();
        let finder = ManifestFileFinder { ignore_tests: true, include_themes: false };
        finder.find(base, &mut |basename, pathname, _| {
            if basename.starts_with('_') || !basename.ends_with(".php") || basename == "index.php" {
                return;
            }
            let Ok(src) = std::fs::read(pathname) else { return };
            for d in parse_declarations(&String::from_utf8_lossy(&src), pathname) {
                r.decls.entry(d.name.to_lowercase()).or_insert_with(|| Rc::new(d));
            }
        });
        r.load_composer(base);
        r
    }

    /// define($name, $value)
    pub fn define(&mut self, name: &str, value: ConfigValue) {
        self.constants.insert(name.to_string(), value);
    }

    /// vendor/composer/autoload_psr4.php and autoload_classmap.php
    fn load_composer(&mut self, base: &Path) {
        let vendor = base.join("vendor");
        let quoted = regex::Regex::new(r"'((?:[^'\\]|\\.)*)'").unwrap();
        let dir = regex::Regex::new(r"\$(vendorDir|baseDir) \. '((?:[^'\\]|\\.)*)'").unwrap();
        let unq = |s: &str| s.replace("\\\\", "\\").replace("\\'", "'");
        let root = |which: &str| if which == "vendorDir" { vendor.clone() } else { base.to_path_buf() };
        if let Ok(src) = std::fs::read_to_string(vendor.join("composer/autoload_psr4.php")) {
            for line in src.lines().filter(|l| l.contains("=>")) {
                let Some(prefix) = quoted.captures(line).map(|c| unq(&c[1])) else { continue };
                let dirs = dir.captures_iter(line).map(|c| root(&c[1]).join(unq(&c[2]).trim_start_matches('/'))).collect();
                self.psr4.push((prefix, dirs));
            }
        }
        if let Ok(src) = std::fs::read_to_string(vendor.join("composer/autoload_classmap.php")) {
            for line in src.lines().filter(|l| l.contains("=>")) {
                let (Some(class), Some(d)) = (quoted.captures(line), dir.captures(line)) else { continue };
                self.classmap.insert(unq(&class[1]).to_lowercase(), root(&d[1]).join(unq(&d[2]).trim_start_matches('/')));
            }
        }
        // the longest prefix first, as composer tries them
        self.psr4.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    }

    /// The file composer's autoloader loads for a class
    fn autoload_file(&self, class: &str) -> Option<PathBuf> {
        if let Some(p) = self.classmap.get(&class.to_lowercase()) {
            return Some(p.clone());
        }
        for (prefix, dirs) in &self.psr4 {
            if let Some(rest) = class.strip_prefix(prefix.as_str()) {
                for d in dirs {
                    let f = d.join(format!("{}.php", rest.replace('\\', "/")));
                    if f.is_file() {
                        return Some(f);
                    }
                }
            }
        }
        None
    }

    /// The declaration of a class, from the modules or else via the composer autoloader (cached).
    pub fn get(&self, class: &str) -> Option<Rc<ClassDecl>> {
        let class = class.trim_start_matches('\\');
        let lower = class.to_lowercase();
        if let Some(d) = self.decls.get(&lower) {
            return Some(d.clone());
        }
        if let Some(d) = self.autoloaded.borrow().get(&lower) {
            return d.clone();
        }
        let found = self.autoload_file(class).and_then(|f| {
            let src = std::fs::read(&f).ok()?;
            parse_declarations(&String::from_utf8_lossy(&src), &f).into_iter().find(|d| d.name.eq_ignore_ascii_case(class)).map(Rc::new)
        });
        self.autoloaded.borrow_mut().insert(lower, found.clone());
        found
    }

    /// class_exists() / interface_exists() / trait_exists() through the autoloader: the
    /// declaration and everything it extends, implements and uses can be loaded (a name without
    /// a namespace that isn't declared is taken for one of PHP's own)
    pub fn type_exists(&self, class: &str) -> bool {
        self.type_exists_depth(class, 0)
    }

    fn type_exists_depth(&self, class: &str, depth: usize) -> bool {
        if depth > 32 {
            return false;
        }
        let Some(decl) = self.get(class) else { return !class.trim_start_matches('\\').contains('\\') };
        decl.parent.iter().chain(decl.interfaces.iter()).chain(decl.traits.iter()).all(|c| self.type_exists_depth(c, depth + 1))
    }

    /// The statics of a class: its own, then those of its traits (and their traits)
    pub fn statics(&self, class: &str) -> Vec<(StaticProp, String)> {
        let Some(decl) = self.get(class) else { return vec![] };
        let mut out: Vec<(StaticProp, String)> = vec![];
        for p in &decl.statics {
            out.push((p.clone(), decl.name.clone()));
        }
        let mut seen = vec![];
        self.trait_statics(&decl, &mut out, &mut seen);
        out
    }

    fn trait_statics(&self, decl: &ClassDecl, out: &mut Vec<(StaticProp, String)>, seen: &mut Vec<String>) {
        for t in &decl.traits {
            let Some(td) = self.get(t) else { continue };
            if seen.contains(&td.name) {
                continue;
            }
            seen.push(td.name.clone());
            for p in &td.statics {
                if !out.iter().any(|(o, _)| o.name == p.name) {
                    out.push((p.clone(), td.name.clone()));
                }
            }
            self.trait_statics(&td, out, seen);
        }
    }

    /// A class constant, looked up through the class, its traits, parents and interfaces
    pub fn class_const(&self, class: &str, name: &str, depth: usize) -> Option<Value> {
        if depth > 32 {
            return None;
        }
        let Some(decl) = self.get(class) else { return builtin_class_const(class, name).map(Value::V) };
        if decl.enum_cases.iter().any(|c| c == name) {
            return Some(Value::Object);
        }
        if let Some((_, e)) = decl.consts.iter().find(|(n, _)| n == name) {
            return Some(self.eval(e, &decl.name, depth + 1));
        }
        for t in &decl.traits {
            if let Some(v) = self.get(t).and_then(|td| td.consts.iter().find(|(n, _)| n == name).map(|(_, e)| e.clone())) {
                return Some(self.eval(&v, &decl.name, depth + 1));
            }
        }
        if let Some(p) = &decl.parent {
            if let Some(v) = self.class_const(p, name, depth + 1) {
                return Some(v);
            }
        }
        for i in &decl.interfaces {
            if let Some(v) = self.class_const(i, name, depth + 1) {
                return Some(v);
            }
        }
        None
    }

    fn class_ref(&self, class: &str, ctx: &str) -> String {
        match class {
            "self" | "static" => ctx.to_string(),
            "parent" => self.get(ctx).and_then(|d| d.parent.clone()).unwrap_or_default(),
            c => c.to_string(),
        }
    }

    /// Evaluates a constant expression in the context of a class (self::, __CLASS__)
    pub fn eval(&self, e: &Expr, ctx: &str, depth: usize) -> Value {
        use ConfigValue as C;
        match e {
            Expr::Lit(v) => Value::V(v.clone()),
            Expr::Object => Value::Object,
            Expr::MagicClass => Value::V(C::Str(ctx.to_string())),
            Expr::ClassName(c) => Value::V(C::Str(self.class_ref(c, ctx))),
            Expr::ClassConst(c, n) => {
                let class = self.class_ref(c, ctx);
                match self.class_const(&class, n, depth) {
                    Some(v) => v,
                    None => {
                        self.unresolved.borrow_mut().push(format!("{class}::{n}"));
                        Value::V(C::Null)
                    }
                }
            }
            Expr::Const(n) => match self.constants.get(n).cloned().or_else(|| global_const(n)) {
                Some(v) => Value::V(v),
                None => {
                    self.unresolved.borrow_mut().push(n.clone());
                    Value::V(C::Null)
                }
            },
            Expr::Array(items) => {
                let mut arr = PhpArray::new();
                for (k, v, spread) in items {
                    let Value::V(val) = self.eval(v, ctx, depth) else { return Value::Object };
                    if *spread {
                        if let C::Array(a) = val {
                            for (kk, vv) in a.iter() {
                                match kk {
                                    Key::Int(_) => arr.push(vv.clone()),
                                    k => arr.insert(k.clone(), vv.clone()),
                                }
                            }
                        }
                        continue;
                    }
                    match k {
                        None => arr.push(val),
                        Some(k) => {
                            let Value::V(kv) = self.eval(k, ctx, depth) else { return Value::Object };
                            arr.insert(array_key(&kv), val);
                        }
                    }
                }
                Value::V(C::Array(arr))
            }
            Expr::Unary(op, inner) => {
                let Value::V(v) = self.eval(inner, ctx, depth) else { return Value::Object };
                Value::V(match op {
                    '-' => match v {
                        C::Int(i) => C::Int(-i),
                        C::Float(f) => C::Float(-f),
                        o => C::Int(-to_int(&o)),
                    },
                    '+' => v,
                    '!' => C::Bool(v.is_empty()),
                    '~' => C::Int(!to_int(&v)),
                    _ => v,
                })
            }
            Expr::Ternary(c, t, f) => {
                let Value::V(cv) = self.eval(c, ctx, depth) else { return Value::Object };
                if !cv.is_empty() {
                    match t {
                        Some(t) => self.eval(t, ctx, depth),
                        None => Value::V(cv),
                    }
                } else {
                    self.eval(f, ctx, depth)
                }
            }
            Expr::Binary(op, a, b) => {
                let Value::V(av) = self.eval(a, ctx, depth) else { return Value::Object };
                if *op == "??" {
                    return if av.is_null() { self.eval(b, ctx, depth) } else { Value::V(av) };
                }
                let Value::V(bv) = self.eval(b, ctx, depth) else { return Value::Object };
                Value::V(binary(op, &av, &bv))
            }
        }
    }
}

fn to_int(v: &ConfigValue) -> i64 {
    match v {
        ConfigValue::Int(i) => *i,
        ConfigValue::Float(f) => *f as i64,
        ConfigValue::Bool(b) => *b as i64,
        ConfigValue::Str(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn to_float(v: &ConfigValue) -> f64 {
    match v {
        ConfigValue::Float(f) => *f,
        ConfigValue::Str(s) => s.trim().parse().unwrap_or(0.0),
        o => to_int(o) as f64,
    }
}

fn binary(op: &str, a: &ConfigValue, b: &ConfigValue) -> ConfigValue {
    use ConfigValue as C;
    let float = matches!(a, C::Float(_)) || matches!(b, C::Float(_));
    match op {
        "." => C::Str(format!("{}{}", a.to_php_string(), b.to_php_string())),
        "|" => C::Int(to_int(a) | to_int(b)),
        "&" => C::Int(to_int(a) & to_int(b)),
        "^" => C::Int(to_int(a) ^ to_int(b)),
        "<<" => C::Int(to_int(a) << to_int(b)),
        ">>" => C::Int(to_int(a) >> to_int(b)),
        "&&" => C::Bool(!a.is_empty() && !b.is_empty()),
        "||" => C::Bool(!a.is_empty() || !b.is_empty()),
        "+" | "-" | "*" if !float => {
            let (x, y) = (to_int(a), to_int(b));
            let r = match op {
                "+" => x.checked_add(y),
                "-" => x.checked_sub(y),
                _ => x.checked_mul(y),
            };
            r.map(C::Int).unwrap_or_else(|| {
                let (x, y) = (x as f64, y as f64);
                C::Float(match op {
                    "+" => x + y,
                    "-" => x - y,
                    _ => x * y,
                })
            })
        }
        "+" => C::Float(to_float(a) + to_float(b)),
        "-" => C::Float(to_float(a) - to_float(b)),
        "*" => C::Float(to_float(a) * to_float(b)),
        "/" => {
            let (x, y) = (to_float(a), to_float(b));
            let r = x / y;
            if !float && r.fract() == 0.0 && to_int(a) % to_int(b).max(1) == 0 {
                C::Int(r as i64)
            } else {
                C::Float(r)
            }
        }
        "%" => C::Int(to_int(a) % to_int(b).max(1)),
        "**" => {
            let r = to_float(a).powf(to_float(b));
            if !float && to_int(b) >= 0 && r.abs() < 9.2e18 {
                C::Int(r as i64)
            } else {
                C::Float(r)
            }
        }
        "==" => C::Bool(a.to_php_string() == b.to_php_string()),
        "!=" => C::Bool(a.to_php_string() != b.to_php_string()),
        "<" => C::Bool(to_float(a) < to_float(b)),
        ">" => C::Bool(to_float(a) > to_float(b)),
        "<=" => C::Bool(to_float(a) <= to_float(b)),
        ">=" => C::Bool(to_float(a) >= to_float(b)),
        _ => C::Null,
    }
}

/// An array key from a value (PHP's key casts)
fn array_key(v: &ConfigValue) -> Key {
    match v {
        ConfigValue::Int(i) => Key::Int(*i),
        ConfigValue::Bool(b) => Key::Int(*b as i64),
        ConfigValue::Float(f) => Key::Int(*f as i64),
        ConfigValue::Null => Key::Str(String::new()),
        ConfigValue::Str(s) => Key::from_str_key(s),
        ConfigValue::Array(_) => Key::Str(String::new()),
    }
}

/// The PHP global constants used in the config defaults
fn global_const(name: &str) -> Option<ConfigValue> {
    use ConfigValue as C;
    Some(match name {
        "PHP_EOL" => C::Str("\n".into()),
        "PHP_INT_MAX" => C::Int(i64::MAX),
        "PHP_INT_MIN" => C::Int(i64::MIN),
        "PHP_INT_SIZE" => C::Int(8),
        "PHP_FLOAT_EPSILON" => C::Float(f64::EPSILON),
        "DIRECTORY_SEPARATOR" => C::Str("/".into()),
        "E_ERROR" => C::Int(1),
        "E_WARNING" => C::Int(2),
        "E_PARSE" => C::Int(4),
        "E_NOTICE" => C::Int(8),
        "E_USER_ERROR" => C::Int(256),
        "E_USER_WARNING" => C::Int(512),
        "E_USER_NOTICE" => C::Int(1024),
        "E_STRICT" => C::Int(2048),
        "E_DEPRECATED" => C::Int(8192),
        "E_USER_DEPRECATED" => C::Int(16384),
        "E_ALL" => C::Int(32767),
        "ENT_QUOTES" => C::Int(3),
        "ENT_COMPAT" => C::Int(2),
        "ENT_HTML5" => C::Int(48),
        "ENT_SUBSTITUTE" => C::Int(8),
        "JSON_PRETTY_PRINT" => C::Int(128),
        "JSON_UNESCAPED_SLASHES" => C::Int(64),
        "JSON_UNESCAPED_UNICODE" => C::Int(256),
        "JSON_THROW_ON_ERROR" => C::Int(4194304),
        "JSON_HEX_TAG" => C::Int(1),
        "JSON_HEX_AMP" => C::Int(2),
        "JSON_HEX_APOS" => C::Int(4),
        "JSON_HEX_QUOT" => C::Int(8),
        "JSON_FORCE_OBJECT" => C::Int(16),
        "PASSWORD_DEFAULT" => C::Str("2y".into()),
        "PASSWORD_BCRYPT" => C::Str("2y".into()),
        "LC_ALL" => C::Int(6),
        "M_PI" => C::Float(std::f64::consts::PI),
        "SORT_REGULAR" => C::Int(0),
        "SORT_NUMERIC" => C::Int(1),
        "SORT_STRING" => C::Int(2),
        "SORT_NATURAL" => C::Int(6),
        "SORT_FLAG_CASE" => C::Int(8),
        "PREG_SPLIT_NO_EMPTY" => C::Int(1),
        "PHP_URL_HOST" => C::Int(1),
        "PHP_URL_PATH" => C::Int(5),
        "INF" => C::Float(f64::INFINITY),
        _ => return None,
    })
}

/// Constants of PHP's own and non-module classes used in the config defaults
fn builtin_class_const(class: &str, name: &str) -> Option<ConfigValue> {
    use ConfigValue as C;
    Some(match (class.trim_start_matches('\\').to_lowercase().as_str(), name) {
        ("pdo", "ATTR_ERRMODE") => C::Int(3),
        ("pdo", "ERRMODE_EXCEPTION") => C::Int(2),
        ("datetimeinterface", "ATOM") | ("datetime", "ATOM") => C::Str("Y-m-d\\TH:i:sP".into()),
        ("intldateformatter", "SHORT") | ("numberformatter", "DECIMAL") => C::Int(1),
        ("intldateformatter", "MEDIUM") | ("numberformatter", "CURRENCY") => C::Int(2),
        ("intldateformatter", "LONG") | ("numberformatter", "PERCENT") => C::Int(3),
        ("intldateformatter", "FULL") => C::Int(0),
        ("intldateformatter", "NONE") => C::Int(-1),
        _ => return None,
    })
}
