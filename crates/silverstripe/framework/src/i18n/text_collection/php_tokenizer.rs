//! PHP's token_get_all() for what i18nTextCollector reads: the token ids it tests (T_STRING,
//! T_VARIABLE, T_CONSTANT_ENCAPSED_STRING, T_USE, T_NAMESPACE, T_CLASS, …), names, strings with
//! interpolation, heredocs, comments, casts and the operators that contain `.`, `,`, `)` or `;`
//! characters. Not a SilverStripe class: PHP itself provides the tokenizer.

/// A token id (the ones the collector distinguishes; every other keyword is `Keyword`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    /// `T_INLINE_HTML`
    InlineHtml,
    /// `T_OPEN_TAG`
    OpenTag,
    /// `T_CLOSE_TAG`
    CloseTag,
    /// `T_WHITESPACE`
    Whitespace,
    /// `T_COMMENT`
    Comment,
    /// `T_DOC_COMMENT`
    DocComment,
    /// `T_VARIABLE`
    Variable,
    /// T_STRING: identifiers (and self, parent, true, …)
    String,
    /// `T_NAME_QUALIFIED`
    NameQualified,
    /// `T_NAME_FULLY_QUALIFIED`
    NameFullyQualified,
    /// `T_NAME_RELATIVE`
    NameRelative,
    /// `T_NS_SEPARATOR`
    NsSeparator,
    /// `T_CONSTANT_ENCAPSED_STRING`
    ConstantEncapsedString,
    /// `T_ENCAPSED_AND_WHITESPACE`
    EncapsedAndWhitespace,
    /// `T_START_HEREDOC`
    StartHeredoc,
    /// `T_END_HEREDOC`
    EndHeredoc,
    /// `T_CURLY_OPEN`
    CurlyOpen,
    /// `T_DOLLAR_OPEN_CURLY_BRACES`
    DollarOpenCurlyBraces,
    /// `T_STRING_VARNAME`
    StringVarname,
    /// `T_NUM_STRING`
    NumString,
    /// `T_LNUMBER`
    LNumber,
    /// `T_DNUMBER`
    DNumber,
    /// Any cast token (`T_INT_CAST`, `T_STRING_CAST`, …).
    Cast,
    /// `T_DOUBLE_COLON`
    DoubleColon,
    /// `T_CONCAT_EQUAL`
    ConcatEqual,
    /// `T_ELLIPSIS`
    Ellipsis,
    /// `T_OBJECT_OPERATOR`
    ObjectOperator,
    /// `T_NULLSAFE_OBJECT_OPERATOR`
    NullsafeObjectOperator,
    /// any other multi-character operator (=>, ==, ++, ??, <<=, …)
    Operator,
    /// `T_CLASS`
    Class,
    /// `T_TRAIT`
    Trait,
    /// `T_USE`
    Use,
    /// `T_NAMESPACE`
    Namespace,
    /// `T_ARRAY`
    Array,
    /// `T_STATIC`
    Static,
    /// `T_CLASS_C`
    ClassC,
    /// `T_TRAIT_C`
    TraitC,
    /// `T_ATTRIBUTE`
    Attribute,
    /// any other reserved word (function, public, as, new, …)
    Keyword,
}

/// One token: a single character (`(`, `;`, `.`, …) or an id with its text and line
#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    /// A single-character token.
    Char(char),
    /// A token with an id, its source text and its (1-based) line number.
    Tok {
        /// The token id.
        id: Id,
        /// The source text of the token.
        text: String,
        /// The line the token starts on.
        line: usize,
    },
}

impl Token {
    /// The token id, or `None` for a single-character token.
    pub fn id(&self) -> Option<Id> {
        match self {
            Token::Tok { id, .. } => Some(*id),
            Token::Char(_) => None,
        }
    }
}

const KEYWORDS: &[&str] = &[
    "abstract", "and", "as", "break", "callable", "case", "catch", "clone", "const", "continue", "declare", "default", "do", "echo",
    "else", "elseif", "empty", "enddeclare", "endfor", "endforeach", "endif", "endswitch", "endwhile", "eval", "exit", "die",
    "extends", "final", "finally", "fn", "for", "foreach", "function", "global", "goto", "if", "implements", "include",
    "include_once", "instanceof", "insteadof", "interface", "isset", "list", "match", "new", "or", "print", "private",
    "protected", "public", "readonly", "require", "require_once", "return", "switch", "throw", "try", "unset", "var", "while",
    "xor", "yield", "__function__", "__method__", "__line__", "__file__", "__dir__", "__namespace__", "__halt_compiler",
];

const CASTS: &[&str] = &["int", "integer", "bool", "boolean", "float", "double", "real", "string", "binary", "array", "object", "unset"];

/// Multi-character operators, longest first
const OPERATORS: &[&str] = &[
    "<<=", ">>=", "**=", "...", "<=>", "===", "!==", "??=", "?->", "<<", ">>", "**", "==", "!=", "<>", "<=", ">=", "&&", "||", "++", "--",
    "+=", "-=", "*=", "/=", ".=", "%=", "&=", "|=", "^=", "->", "=>", "::", "??",
];

fn is_label_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_label(b: u8) -> bool {
    is_label_start(b) || b.is_ascii_digit()
}

struct Lexer<'a> {
    s: &'a [u8],
    src: &'a str,
    i: usize,
    line: usize,
    out: Vec<Token>,
}

impl<'a> Lexer<'a> {
    fn push(&mut self, id: Id, start: usize) {
        let text = self.src[start..self.i].to_string();
        let line = self.line;
        self.line += text.matches('\n').count();
        self.out.push(Token::Tok { id, text, line });
    }

    fn push_char(&mut self, c: u8) {
        self.out.push(Token::Char(c as char));
        self.i += 1;
    }

    fn peek(&self, off: usize) -> u8 {
        *self.s.get(self.i + off).unwrap_or(&0)
    }

    fn starts_with(&self, t: &str) -> bool {
        self.s[self.i..].starts_with(t.as_bytes())
    }

    fn starts_with_ci(&self, t: &str) -> bool {
        self.s.len() >= self.i + t.len() && self.s[self.i..self.i + t.len()].eq_ignore_ascii_case(t.as_bytes())
    }

    /// Outside PHP tags: inline HTML until `<?php` / `<?=` / `<?`
    fn inline_html(&mut self) {
        let start = self.i;
        while self.i < self.s.len() {
            if self.starts_with("<?") {
                break;
            }
            self.i += 1;
        }
        if self.i > start {
            self.push(Id::InlineHtml, start);
        }
        if self.i < self.s.len() {
            let start = self.i;
            if self.starts_with_ci("<?php") && matches!(self.peek(5), b' ' | b'\t' | b'\n' | b'\r' | 0) {
                self.i += 5;
                if self.peek(0) == b'\r' && self.peek(1) == b'\n' {
                    self.i += 2;
                } else if matches!(self.peek(0), b' ' | b'\t' | b'\n' | b'\r') {
                    self.i += 1;
                }
            } else if self.starts_with("<?=") {
                self.i += 3;
            } else {
                self.i += 2;
            }
            self.push(Id::OpenTag, start);
        }
    }

    fn run(mut self) -> Vec<Token> {
        let mut in_php = false;
        while self.i < self.s.len() {
            if !in_php {
                self.inline_html();
                in_php = true;
                continue;
            }
            let c = self.peek(0);
            let start = self.i;
            if c.is_ascii_whitespace() {
                while self.i < self.s.len() && self.peek(0).is_ascii_whitespace() {
                    self.i += 1;
                }
                self.push(Id::Whitespace, start);
            } else if self.starts_with("?>") {
                self.i += 2;
                if self.peek(0) == b'\n' {
                    self.i += 1;
                } else if self.peek(0) == b'\r' && self.peek(1) == b'\n' {
                    self.i += 2;
                }
                self.push(Id::CloseTag, start);
                in_php = false;
            } else if self.starts_with("#[") {
                self.i += 2;
                self.push(Id::Attribute, start);
            } else if c == b'#' || self.starts_with("//") {
                // a line comment ends at the newline or before `?>`
                while self.i < self.s.len() && self.peek(0) != b'\n' && !self.starts_with("?>") {
                    if self.peek(0) == b'\r' {
                        break;
                    }
                    self.i += 1;
                }
                if self.peek(0) == b'\n' {
                    self.i += 1;
                } else if self.peek(0) == b'\r' {
                    self.i += if self.peek(1) == b'\n' { 2 } else { 1 };
                }
                self.push(Id::Comment, start);
            } else if self.starts_with("/*") {
                let doc = self.starts_with("/**") && matches!(self.peek(3), b' ' | b'\t' | b'\n' | b'\r');
                self.i += 2;
                while self.i < self.s.len() && !self.starts_with("*/") {
                    self.i += 1;
                }
                self.i = (self.i + 2).min(self.s.len());
                self.push(if doc { Id::DocComment } else { Id::Comment }, start);
            } else if c == b'$' && is_label_start(self.peek(1)) {
                self.i += 1;
                while is_label(self.peek(0)) {
                    self.i += 1;
                }
                self.push(Id::Variable, start);
            } else if c == b'\'' {
                self.single_quoted();
            } else if c == b'"' {
                self.double_quoted();
            } else if c == b'`' {
                self.push_char(c);
                self.interpolated(b'`', None);
                if self.peek(0) == b'`' {
                    self.push_char(b'`');
                }
            } else if self.starts_with("<<<") && self.heredoc() {
                // handled
            } else if c.is_ascii_digit() || (c == b'.' && self.peek(1).is_ascii_digit()) {
                self.number();
            } else if c == b'(' && self.cast() {
                // handled
            } else if is_label_start(c) || (c == b'\\' && is_label_start(self.peek(1))) {
                self.name();
            } else if let Some(op) = OPERATORS.iter().find(|o| self.starts_with(o)) {
                self.i += op.len();
                let id = match *op {
                    "::" => Id::DoubleColon,
                    ".=" => Id::ConcatEqual,
                    "..." => Id::Ellipsis,
                    "->" => Id::ObjectOperator,
                    "?->" => Id::NullsafeObjectOperator,
                    _ => Id::Operator,
                };
                self.push(id, start);
                if matches!(id, Id::ObjectOperator | Id::NullsafeObjectOperator) {
                    self.property_name();
                }
            } else if c == b'\\' {
                self.i += 1;
                self.push(Id::NsSeparator, start);
            } else {
                // a single character (multi-byte UTF-8 kept whole)
                let ch = self.src[self.i..].chars().next().unwrap_or('\0');
                self.out.push(Token::Char(ch));
                self.i += ch.len_utf8();
            }
        }
        self.out
    }

    /// after `->`: optional whitespace, then a name is always T_STRING
    fn property_name(&mut self) {
        let start = self.i;
        while self.peek(0).is_ascii_whitespace() {
            self.i += 1;
        }
        if self.i > start {
            self.push(Id::Whitespace, start);
        }
        if is_label_start(self.peek(0)) {
            let start = self.i;
            while is_label(self.peek(0)) {
                self.i += 1;
            }
            self.push(Id::String, start);
        }
    }

    fn single_quoted(&mut self) {
        let start = self.i;
        self.i += 1;
        while self.i < self.s.len() {
            match self.peek(0) {
                b'\\' => self.i += 2,
                b'\'' => {
                    self.i += 1;
                    break;
                }
                _ => self.i += 1,
            }
        }
        self.i = self.i.min(self.s.len());
        self.push(Id::ConstantEncapsedString, start);
    }

    /// Does the text from `i` (inside a "…" string or heredoc) interpolate before `end`?
    fn has_interpolation(&self, end: Option<u8>) -> bool {
        let mut j = self.i;
        while j < self.s.len() {
            let b = self.s[j];
            if Some(b) == end {
                return false;
            }
            match b {
                b'\\' => j += 2,
                b'$' if j + 1 < self.s.len() && (is_label_start(self.s[j + 1]) || self.s[j + 1] == b'{') => return true,
                b'{' if j + 1 < self.s.len() && self.s[j + 1] == b'$' => return true,
                _ => j += 1,
            }
        }
        false
    }

    fn double_quoted(&mut self) {
        let start = self.i;
        self.i += 1;
        if !self.has_interpolation(Some(b'"')) {
            while self.i < self.s.len() {
                match self.peek(0) {
                    b'\\' => self.i += 2,
                    b'"' => {
                        self.i += 1;
                        break;
                    }
                    _ => self.i += 1,
                }
            }
            self.i = self.i.min(self.s.len());
            self.push(Id::ConstantEncapsedString, start);
            return;
        }
        self.i = start;
        self.push_char(b'"');
        self.interpolated(b'"', None);
        if self.peek(0) == b'"' {
            self.push_char(b'"');
        }
    }

    /// The inside of an interpolating string up to `end` (or the heredoc closing label)
    fn interpolated(&mut self, end: u8, heredoc_label: Option<&str>) {
        let mut start = self.i;
        let at_end = |l: &Lexer, i: usize| -> bool {
            match heredoc_label {
                Some(label) => heredoc_end_at(l.s, i, label).is_some(),
                None => i < l.s.len() && l.s[i] == end,
            }
        };
        while self.i < self.s.len() && !at_end(self, self.i) {
            let b = self.peek(0);
            if b == b'\\' {
                self.i += 2;
                continue;
            }
            if b == b'$' && is_label_start(self.peek(1)) {
                if self.i > start {
                    self.push(Id::EncapsedAndWhitespace, start);
                }
                let vs = self.i;
                self.i += 1;
                while is_label(self.peek(0)) {
                    self.i += 1;
                }
                self.push(Id::Variable, vs);
                if self.peek(0) == b'[' {
                    self.push_char(b'[');
                    let ks = self.i;
                    if self.peek(0) == b'$' {
                        self.i += 1;
                        while is_label(self.peek(0)) {
                            self.i += 1;
                        }
                        self.push(Id::Variable, ks);
                    } else if self.peek(0).is_ascii_digit() || self.peek(0) == b'-' {
                        while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'-' {
                            self.i += 1;
                        }
                        self.push(Id::NumString, ks);
                    } else {
                        while is_label(self.peek(0)) {
                            self.i += 1;
                        }
                        self.push(Id::String, ks);
                    }
                    if self.peek(0) == b']' {
                        self.push_char(b']');
                    }
                } else if self.starts_with("->") && is_label_start(self.peek(2)) {
                    let os = self.i;
                    self.i += 2;
                    self.push(Id::ObjectOperator, os);
                    let ns = self.i;
                    while is_label(self.peek(0)) {
                        self.i += 1;
                    }
                    self.push(Id::String, ns);
                }
                start = self.i;
                continue;
            }
            if (b == b'{' && self.peek(1) == b'$') || (b == b'$' && self.peek(1) == b'{') {
                if self.i > start {
                    self.push(Id::EncapsedAndWhitespace, start);
                }
                let os = self.i;
                self.i += if b == b'{' { 1 } else { 2 };
                self.push(if b == b'{' { Id::CurlyOpen } else { Id::DollarOpenCurlyBraces }, os);
                if b == b'$' && is_label_start(self.peek(0)) {
                    let ns = self.i;
                    let mut j = self.i;
                    while j < self.s.len() && is_label(self.s[j]) {
                        j += 1;
                    }
                    if j < self.s.len() && (self.s[j] == b'}' || self.s[j] == b'[') {
                        self.i = j;
                        self.push(Id::StringVarname, ns);
                    }
                }
                self.php_until_brace();
                start = self.i;
                continue;
            }
            self.i += 1;
        }
        if self.i > start {
            self.push(Id::EncapsedAndWhitespace, start);
        }
    }

    /// PHP code inside `{$…}` up to its matching `}`
    fn php_until_brace(&mut self) {
        let mut depth = 0;
        while self.i < self.s.len() {
            let c = self.peek(0);
            if c == b'}' && depth == 0 {
                self.push_char(b'}');
                return;
            }
            let before = self.out.len();
            // lex one PHP token
            let sub = Lexer { s: self.s, src: self.src, i: self.i, line: self.line, out: vec![] }.one();
            let (toks, ni, nl) = sub;
            for t in &toks {
                if let Token::Char('{') = t {
                    depth += 1;
                } else if let Token::Char('}') = t {
                    depth -= 1;
                }
            }
            self.out.extend(toks);
            self.i = ni;
            self.line = nl;
            if self.out.len() == before && self.i < self.s.len() {
                self.i += 1;
            }
        }
    }

    /// Lex exactly one token in PHP mode (for `{$…}`)
    fn one(mut self) -> (Vec<Token>, usize, usize) {
        let save = self.s;
        let end = self.i;
        // run a lexer over the rest but stop after the first token
        let mut l = Lexer { s: save, src: self.src, i: end, line: self.line, out: vec![] };
        l.step();
        self.out = l.out;
        (self.out, l.i, l.line)
    }

    /// One step of run() in PHP mode
    fn step(&mut self) {
        let c = self.peek(0);
        let start = self.i;
        if c.is_ascii_whitespace() {
            while self.i < self.s.len() && self.peek(0).is_ascii_whitespace() {
                self.i += 1;
            }
            self.push(Id::Whitespace, start);
        } else if c == b'$' && is_label_start(self.peek(1)) {
            self.i += 1;
            while is_label(self.peek(0)) {
                self.i += 1;
            }
            self.push(Id::Variable, start);
        } else if c == b'\'' {
            self.single_quoted();
        } else if c == b'"' {
            self.double_quoted();
        } else if c.is_ascii_digit() {
            self.number();
        } else if is_label_start(c) || (c == b'\\' && is_label_start(self.peek(1))) {
            self.name();
        } else if let Some(op) = OPERATORS.iter().find(|o| self.starts_with(o)) {
            self.i += op.len();
            let id = match *op {
                "::" => Id::DoubleColon,
                "->" => Id::ObjectOperator,
                "?->" => Id::NullsafeObjectOperator,
                _ => Id::Operator,
            };
            self.push(id, start);
            if matches!(id, Id::ObjectOperator | Id::NullsafeObjectOperator) {
                self.property_name();
            }
        } else {
            let ch = self.src[self.i..].chars().next().unwrap_or('\0');
            self.out.push(Token::Char(ch));
            self.i += ch.len_utf8();
        }
    }

    fn number(&mut self) {
        let start = self.i;
        let mut float = false;
        if self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X' | b'b' | b'B' | b'o' | b'O') {
            self.i += 2;
            while self.peek(0).is_ascii_hexdigit() || self.peek(0) == b'_' {
                self.i += 1;
            }
        } else {
            while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
                self.i += 1;
            }
            if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() || (self.peek(0) == b'.' && !matches!(self.peek(1), b'.' | b'=')) {
                float = true;
                self.i += 1;
                while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
                    self.i += 1;
                }
            }
            if matches!(self.peek(0), b'e' | b'E')
                && (self.peek(1).is_ascii_digit() || (matches!(self.peek(1), b'+' | b'-') && self.peek(2).is_ascii_digit()))
            {
                float = true;
                self.i += 2;
                while self.peek(0).is_ascii_digit() {
                    self.i += 1;
                }
            }
        }
        self.push(if float { Id::DNumber } else { Id::LNumber }, start);
    }

    /// `(int)`, `( string )`, …
    fn cast(&mut self) -> bool {
        let mut j = self.i + 1;
        while j < self.s.len() && matches!(self.s[j], b' ' | b'\t') {
            j += 1;
        }
        let ws = j;
        while j < self.s.len() && self.s[j].is_ascii_alphabetic() {
            j += 1;
        }
        let word = self.src[ws..j].to_ascii_lowercase();
        while j < self.s.len() && matches!(self.s[j], b' ' | b'\t') {
            j += 1;
        }
        if j < self.s.len() && self.s[j] == b')' && CASTS.contains(&word.as_str()) {
            let start = self.i;
            self.i = j + 1;
            self.push(Id::Cast, start);
            return true;
        }
        false
    }

    /// identifiers, keywords and (qualified) names
    fn name(&mut self) {
        let start = self.i;
        let fully = self.peek(0) == b'\\';
        if fully {
            self.i += 1;
        }
        loop {
            while is_label(self.peek(0)) {
                self.i += 1;
            }
            if self.peek(0) == b'\\' && is_label_start(self.peek(1)) {
                self.i += 1;
                continue;
            }
            break;
        }
        let text = &self.src[start..self.i];
        if fully {
            self.push(Id::NameFullyQualified, start);
            return;
        }
        if text.contains('\\') {
            let id = if text.to_ascii_lowercase().starts_with("namespace\\") { Id::NameRelative } else { Id::NameQualified };
            self.push(id, start);
            return;
        }
        let lower = text.to_ascii_lowercase();
        let id = match lower.as_str() {
            "class" => Id::Class,
            "trait" => Id::Trait,
            "use" => Id::Use,
            "namespace" => Id::Namespace,
            "array" => Id::Array,
            "static" => Id::Static,
            "__class__" => Id::ClassC,
            "__trait__" => Id::TraitC,
            "enum" => {
                // T_ENUM only when a name follows
                let mut j = self.i;
                while j < self.s.len() && self.s[j].is_ascii_whitespace() {
                    j += 1;
                }
                let rest = &self.src[j..];
                if j > self.i && rest.bytes().next().map(is_label_start).unwrap_or(false) && !rest.starts_with("extends") && !rest.starts_with("implements") {
                    Id::Keyword
                } else {
                    Id::String
                }
            }
            l if KEYWORDS.contains(&l) => Id::Keyword,
            _ => Id::String,
        };
        self.push(id, start);
    }

    /// `<<<LABEL`, `<<<"LABEL"`, `<<<'LABEL'` … closing label (PHP 7.3+ flexible syntax)
    fn heredoc(&mut self) -> bool {
        let mut j = self.i + 3;
        while j < self.s.len() && matches!(self.s[j], b' ' | b'\t') {
            j += 1;
        }
        let quote = match self.s.get(j) {
            Some(b'\'') => Some(b'\''),
            Some(b'"') => Some(b'"'),
            _ => None,
        };
        if quote.is_some() {
            j += 1;
        }
        let ls = j;
        if !self.s.get(j).map(|b| is_label_start(*b)).unwrap_or(false) {
            return false;
        }
        while j < self.s.len() && is_label(self.s[j]) {
            j += 1;
        }
        let label = self.src[ls..j].to_string();
        if let Some(q) = quote {
            if self.s.get(j) != Some(&q) {
                return false;
            }
            j += 1;
        }
        if self.s.get(j) == Some(&b'\r') {
            j += 1;
        }
        if self.s.get(j) != Some(&b'\n') {
            return false;
        }
        j += 1;
        let start = self.i;
        self.i = j;
        self.push(Id::StartHeredoc, start);
        let nowdoc = quote == Some(b'\'');
        if nowdoc || !self.has_interpolation_heredoc(&label) {
            let body = self.i;
            while self.i < self.s.len() && heredoc_end_at(self.s, self.i, &label).is_none() {
                // advance to the next line start
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                self.i += 1;
            }
            self.i = self.i.min(self.s.len());
            // the newline before the closing label belongs to the label
            let mut end = self.i;
            if end > body && self.s[end - 1] == b'\n' {
                end -= 1;
                if end > body && self.s[end - 1] == b'\r' {
                    end -= 1;
                }
            }
            if end > body {
                let save = self.i;
                self.i = end;
                self.push(Id::EncapsedAndWhitespace, body);
                self.i = save;
                // count the trailing newline
                self.line += self.src[end..save].matches('\n').count();
            } else {
                self.line += self.src[body..self.i].matches('\n').count();
            }
        } else {
            self.interpolated(0, Some(&label));
        }
        if let Some(len) = heredoc_end_at(self.s, self.i, &label) {
            let start = self.i;
            self.i += len;
            self.push(Id::EndHeredoc, start);
        }
        true
    }

    fn has_interpolation_heredoc(&self, label: &str) -> bool {
        let mut j = self.i;
        while j < self.s.len() && heredoc_end_at(self.s, j, label).is_none() {
            match self.s[j] {
                b'\\' => j += 2,
                b'$' if j + 1 < self.s.len() && (is_label_start(self.s[j + 1]) || self.s[j + 1] == b'{') => return true,
                b'{' if j + 1 < self.s.len() && self.s[j + 1] == b'$' => return true,
                _ => j += 1,
            }
        }
        false
    }
}

/// At a line start (`i` right after a newline, or the body start): optional indentation, the
/// label, then no label character. Returns the length of indentation + label.
fn heredoc_end_at(s: &[u8], i: usize, label: &str) -> Option<usize> {
    if i > 0 && s[i - 1] != b'\n' {
        return None;
    }
    let mut j = i;
    while j < s.len() && matches!(s[j], b' ' | b'\t') {
        j += 1;
    }
    if !s[j..].starts_with(label.as_bytes()) {
        return None;
    }
    let k = j + label.len();
    if k < s.len() && is_label(s[k]) {
        return None;
    }
    Some(k - i)
}

/// token_get_all($source)
pub fn token_get_all(source: &str) -> Vec<Token> {
    Lexer { s: source.as_bytes(), src: source, i: 0, line: 1, out: vec![] }.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(src: &str) -> Vec<String> {
        token_get_all(src)
            .into_iter()
            .filter(|t| t.id() != Some(Id::Whitespace))
            .map(|t| match t {
                Token::Char(c) => c.to_string(),
                Token::Tok { id, text, .. } => format!("{id:?}:{text}"),
            })
            .collect()
    }

    #[test]
    fn basics() {
        let t = ids("<?php\nnamespace Foo\\Bar;\nuse X\\Y as Z;\nclass A { function f() { return _t(__CLASS__ . '.K', \"v $x\"); } }");
        assert_eq!(t[2], "NameQualified:Foo\\Bar");
        assert!(t.contains(&"ClassC:__CLASS__".to_string()));
        assert!(t.contains(&"Variable:$x".to_string()));
        assert!(t.contains(&"EncapsedAndWhitespace:v ".to_string()));
        let t = ids("<?php $a .= 'x'; $b = (string) $c; Foo::class; $o->class;");
        assert!(t.contains(&"ConcatEqual:.=".to_string()));
        assert!(t.contains(&"Cast:(string)".to_string()));
        assert!(t.contains(&"Class:class".to_string()));
        assert!(t.contains(&"String:class".to_string()));
        let t = ids("<?php $x = <<<EOT\n  a $b\n  EOT;\n$y = <<<'N'\nraw\nN;\n");
        assert!(t.contains(&"StartHeredoc:<<<EOT\n".to_string()));
        assert!(t.contains(&"EndHeredoc:  EOT".to_string()));
        assert!(t.contains(&"EncapsedAndWhitespace:raw".to_string()));
    }

    #[test]
    fn lines() {
        let toks = token_get_all("<?php\n// c\nuse Foo;\n");
        let use_line = toks.iter().find_map(|t| match t {
            Token::Tok { id: Id::Use, line, .. } => Some(*line),
            _ => None,
        });
        assert_eq!(use_line, Some(3));
    }
}
