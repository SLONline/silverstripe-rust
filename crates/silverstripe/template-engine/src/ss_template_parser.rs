//! `SilverStripe\TemplateEngine\SSTemplateParser` – the PEG grammar of SSTemplateParser.peg as a recursive descent
//! parser with the same backtracking. PHP compiles a template to PHP code; here the result is the node tree the
//! ScopeManager renders (TemplateParser::compileString()).
//!
//! The rules keep the names and the order of the alternatives of the grammar, so a template parses (or fails, with
//! the same SSTemplateParseException and line) exactly as in PHP. php-peg's whitespace (`<`, `>`, `[`, `]`) is
//! `[ \t]+`; regexes match at the current position only.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::exception::SSTemplateParseException;

/// One step of a lookup: a property or method name, with call arguments.
#[derive(Debug, Clone)]
pub struct Step {
    /// lower-cased name
    pub name: String,
    /// the name as the template writes it (PHP looks fields up case-sensitively, methods not)
    pub orig: String,
    /// `Call: Method:Word ( "(" < :CallArguments? > ")" )?`
    pub args: Option<Vec<Arg>>,
}

/// A lookup: `$A.B(arg).C`.
#[derive(Debug, Clone)]
pub struct Lookup {
    /// The steps in order.
    pub steps: Vec<Step>,
}

/// An Argument by its ArgumentMode (Argument_* of the grammar)
#[derive(Debug, Clone)]
pub enum Arg {
    /// `Null` (string mode)
    Null,
    /// `Boolean` (string mode)
    Bool(bool),
    /// `QuotedString` (the text between the quotes, escapes kept) or `FreeString` (string mode)
    Str(String),
    /// `IntegerOrFloat` – the PHP literal (string mode)
    Num(String),
    /// `$Lookup`, or a bare lookup of more than one step (lookup mode)
    Lookup(Lookup),
    /// a bare one-step lookup (mode 'default'): a lookup or, where the context wants a string, the method name
    Default(String, Lookup),
}

impl Arg {
    /// the argument where the context indicates a lookup (`lookup_php`)
    fn as_lookup(self) -> Arg {
        match self {
            Arg::Default(_, lk) => Arg::Lookup(lk),
            a => a,
        }
    }

    /// the argument where the context indicates a string (`string_php`)
    fn as_string(self) -> Arg {
        match self {
            Arg::Default(name, _) => Arg::Str(name),
            a => a,
        }
    }

    /// ArgumentMode 'string'
    pub fn is_string_mode(&self) -> bool {
        matches!(self, Arg::Null | Arg::Bool(_) | Arg::Str(_) | Arg::Num(_))
    }
}

/// A ComparisonOperator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CmpOp {
    /// `==` or `=`.
    Eq,
    /// `!=`.
    Ne,
    /// `<`.
    Lt,
    /// `>`.
    Gt,
    /// `<=`.
    Le,
    /// `>=`.
    Ge,
}

/// An `if` condition.
#[derive(Debug, Clone)]
pub enum Expr {
    /// `||`.
    Or(Box<Expr>, Box<Expr>),
    /// `&&`.
    And(Box<Expr>, Box<Expr>),
    /// `not` of a PresenceCheck
    Not(Box<Expr>),
    /// PresenceCheck: hasValue() of a lookup, `(bool)` of a string
    Present(Arg),
    /// Comparison of two getOutputValue() / literal values (PHP `==`, `!=`, ...)
    Cmp(Arg, CmpOp, Arg),
}

/// A block added with SSTemplateParser::addOpenBlock() / addClosedBlock(). PHP's callable returns the PHP code of
/// the block at compile time; here `validate` runs at compile time and `render` when the template is rendered.
pub trait TemplateBlock: Send + Sync {
    /// Check the arguments of the block (an `Err` is thrown as SSTemplateParseException)
    fn validate(&self, _args: &[Arg]) -> Result<(), String> {
        Ok(())
    }

    /// The output of the block: `scope` evaluates the arguments, `body` renders the enclosed template of a closed
    /// block
    fn render(&self, scope: &crate::scope_manager::ScopeManager, args: &[Arg], body: Option<&dyn Fn() -> String>) -> String;
}

/// A registered open or closed block in a node tree
#[derive(Clone)]
pub struct BlockHandler(pub Arc<dyn TemplateBlock>);

impl fmt::Debug for BlockHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BlockHandler")
    }
}

/// A node of the parsed template.
#[derive(Debug, Clone)]
pub enum Node {
    /// Literal template text.
    Text(String),
    /// Injection: getOutputValue()
    Lookup(Lookup),
    /// `<% if %>` / `<% else_if %>` branches (condition, body) and the `<% else %>` body.
    If(Vec<(Expr, Vec<Node>)>, Option<Vec<Node>>),
    /// `<% loop %>` (None: loops on the current scope)
    Loop(Option<Lookup>, Vec<Node>),
    /// `<% with %>`: the body rendered with the lookup's value as the scope.
    With(Lookup, Vec<Node>),
    /// `<% include Name arg=... %>`: lookups pass their value, the rest a string
    Include(String, Vec<(String, Arg)>),
    /// `<% require method(args) %>` (lower-cased method, string arguments)
    Require(String, Vec<Arg>),
    /// `<% base_tag %>`.
    BaseTag,
    /// `<% current_page %>`
    CurrentPage,
    /// `<%t Entity 'Default' is 'Context' name=$Value %>`
    Translate {
        /// The entity (translation key)
        key: String,
        /// The default string ('' when not given)
        default: String,
        /// The injection variables (name, argument)
        args: Vec<(String, Arg)>,
    },
    /// `<% uncached %>` (rendered every time)
    Block(Vec<Node>),
    /// `<% cached 'key', $Var if $Cond %>` – parts split by nested (un)cached blocks
    Cached(CacheBlock),
    /// a block added with addOpenBlock() (no body) or addClosedBlock()
    Custom {
        /// The registered block
        handler: BlockHandler,
        /// The block arguments
        args: Vec<Arg>,
        /// The enclosed template of a closed block (`None` for an open block)
        body: Option<Vec<Node>>,
    },
}

/// `<% cached %>`: the cache key arguments, the condition and the parts.
#[derive(Debug, Clone)]
pub struct CacheBlock {
    /// CacheBlockArguments – joined with `_` into the passed key
    pub args: Vec<Arg>,
    /// (`true` for `if`, `false` for `unless`, condition)
    pub cond: Option<(bool, Expr)>,
    /// The template parts and the nested (un)cached blocks, in order.
    pub parts: Vec<CachePart>,
}

/// A part of a cached block.
#[derive(Debug, Clone)]
pub enum CachePart {
    /// CacheBlockTemplate: nodes, sha1 of its source, block index (1-based)
    Template(Vec<Node>, String, usize),
    /// nested `<% cached %>` / `<% uncached %>`
    Nested(Node),
}

/// SSTemplateParser – `.ss` source to the node tree the ScopeManager renders
#[derive(Default, Clone)]
pub struct SSTemplateParser {
    closed_blocks: HashMap<String, Arc<dyn TemplateBlock>>,
    open_blocks: HashMap<String, Arc<dyn TemplateBlock>>,
}

impl fmt::Debug for SSTemplateParser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SSTemplateParser")
            .field("closed_blocks", &self.closed_blocks.keys().collect::<Vec<_>>())
            .field("open_blocks", &self.open_blocks.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl SSTemplateParser {
    /// `__construct()`
    pub fn new() -> Self {
        Self::default()
    }

    /// setClosedBlocks(): replaces all closed blocks
    pub fn set_closed_blocks(&mut self, blocks: Vec<(String, Arc<dyn TemplateBlock>)>) {
        self.closed_blocks.clear();
        for (name, b) in blocks {
            self.add_closed_block(&name, b);
        }
    }

    /// setOpenBlocks(): replaces all open blocks
    pub fn set_open_blocks(&mut self, blocks: Vec<(String, Arc<dyn TemplateBlock>)>) {
        self.open_blocks.clear();
        for (name, b) in blocks {
            self.add_open_block(&name, b);
        }
    }

    /// addClosedBlock(): `<% name args %>...<% end_name %>`
    pub fn add_closed_block(&mut self, name: &str, block: Arc<dyn TemplateBlock>) {
        self.closed_blocks.insert(name.to_string(), block);
    }

    /// addOpenBlock(): `<% name args %>`
    pub fn add_open_block(&mut self, name: &str, block: Arc<dyn TemplateBlock>) {
        self.open_blocks.insert(name.to_string(), block);
    }

    /// compileString(): the node tree of a template (`template_name` is used by the debugging comments)
    pub fn compile_string_with(&self, string: &str, template_name: &str, include_debugging_comments: bool) -> Result<Vec<Node>, SSTemplateParseException> {
        let mut nodes = if string.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B')).is_empty() {
            vec![]
        } else {
            let mut p = Parser { s: string, b: string.as_bytes(), pos: 0, cfg: self };
            // Ignore UTF8 BOM at beginning of string.
            if string.as_bytes().starts_with(&[0xef, 0xbb, 0xbf]) {
                p.pos = 3;
            }
            match p.template(Mode::Top)? {
                Some(n) => n,
                None => return Err(p.exception("Unexpected problem parsing template")),
            }
        };
        if include_debugging_comments && !template_name.is_empty() {
            nodes = debugging_comments(nodes, template_name);
        }
        Ok(nodes)
    }

    /// compileFile()
    pub fn compile_file(&self, template: &std::path::Path) -> Result<Vec<Node>, SSTemplateParseException> {
        let src = std::fs::read_to_string(template).unwrap_or_default();
        self.compile_string_with(&src, &template.display().to_string(), false)
    }
}

impl crate::template_parser::TemplateParser for SSTemplateParser {
    /// SSTemplateParser::compileString()
    fn compile_string(&self, string: &str, template_name: &str) -> Result<Vec<Node>, SSTemplateParseException> {
        self.compile_string_with(string, template_name, false)
    }
}

/// SSTemplateParser::compileString() with the default parser – the node tree of a template
pub fn parse(src: &str) -> Result<Vec<Node>, SSTemplateParseException> {
    SSTemplateParser::default().compile_string_with(src, "", false)
}

/// includeDebuggingComments(): `<!-- template X -->` after the doctype or the `<html>` tag, else around the output
fn debugging_comments(mut nodes: Vec<Node>, name: &str) -> Vec<Node> {
    let text: String = nodes.iter().filter_map(|n| if let Node::Text(t) = n { Some(t.as_str()) } else { None }).collect();
    if text.to_ascii_lowercase().contains("<?xml") {
        return nodes;
    }
    let open = format!("<!-- template {name} -->");
    let close = format!("<!-- end template {name} -->");
    let doctype = regex::Regex::new(r#"(?i)(<!doctype[^>]*("[^"]")*[^>]*>)"#).unwrap();
    if nodes.iter().any(|n| matches!(n, Node::Text(t) if doctype.is_match(t))) {
        for n in nodes.iter_mut() {
            if let Node::Text(t) = n {
                *t = doctype.replace_all(t, |c: &regex::Captures| format!("{}\r\n{open}", &c[1])).into_owned();
            }
        }
        nodes.push(Node::Text(close));
    } else if text.to_ascii_lowercase().contains("<html") {
        let html = regex::Regex::new(r"(?i)(<html[^>]*>)").unwrap();
        let end = regex::Regex::new(r"(?i)(</html[^>]*>)").unwrap();
        for n in nodes.iter_mut() {
            if let Node::Text(t) = n {
                if let Some(m) = html.find(t) {
                    let rest = &t[m.end()..];
                    // a `<html>` inside a comment (e.g. <!--[if IE]><html class="ie"><![endif]-->) gets no comment
                    if rest.contains("<!--") || !rest.contains("-->") {
                        *t = format!("{}{open}{}", &t[..m.end()], rest);
                    }
                }
                *t = end.replace_all(t, |c: &regex::Captures| format!("{close}{}", &c[1])).into_owned();
            }
        }
    } else {
        nodes.insert(0, Node::Text(format!("{open}\r\n")));
        nodes.push(Node::Text(format!("\r\n{close}")));
    }
    nodes
}

/// The `TemplateMatcher` a Template rule runs as
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// TopTemplate: Template plus MismatchedEndBlock
    Top,
    /// Template
    Normal,
    /// CacheRestrictedTemplate: a cache block in it is an error
    Restricted,
    /// CacheBlockTemplate: Template without cache blocks (its nested templates are restricted)
    CacheTpl,
}

impl Mode {
    /// The TemplateMatcher of a block inside a template of this mode
    fn body(self) -> Mode {
        match self {
            Mode::CacheTpl | Mode::Restricted => Mode::Restricted,
            Mode::Top | Mode::Normal => Mode::Normal,
        }
    }
}

type PR<T> = Result<Option<T>, SSTemplateParseException>;

struct Parser<'a> {
    s: &'a str,
    b: &'a [u8],
    pos: usize,
    cfg: &'a SSTemplateParser,
}

fn is_word_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// stripslashes() of the template text (`\0` is a NUL byte, any other escaped character itself)
fn push_unescaped(out: &mut String, c: char) {
    out.push(if c == '0' { '\0' } else { c });
}

impl<'a> Parser<'a> {
    fn exception(&self, msg: &str) -> SSTemplateParseException {
        SSTemplateParseException::new(msg, self.s, self.pos)
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn at(&self, t: &str) -> bool {
        self.b[self.pos..].starts_with(t.as_bytes())
    }

    /// literal()
    fn lit(&mut self, t: &str) -> bool {
        if self.at(t) {
            self.pos += t.len();
            true
        } else {
            false
        }
    }

    /// whitespace(): `[ \t]+`
    fn ws(&mut self) -> bool {
        let st = self.pos;
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
        self.pos > st
    }

    /// Word: `[A-Za-z_][A-Za-z0-9_]*`
    fn word(&mut self) -> Option<&'a str> {
        if !self.peek().is_some_and(is_word_start) {
            return None;
        }
        let st = self.pos;
        while self.peek().is_some_and(is_word) {
            self.pos += 1;
        }
        Some(&self.s[st..self.pos])
    }

    /// Runs `f`; on no match the position is restored
    fn attempt<T>(&mut self, f: impl FnOnce(&mut Self) -> PR<T>) -> PR<T> {
        let st = self.pos;
        let r = f(self)?;
        if r.is_none() {
            self.pos = st;
        }
        Ok(r)
    }

    // ---------------------------------------------------------------- Template

    /// Template: (Comment | Translate | If | Require | CacheBlock | UncachedBlock | Include | ClosedBlock |
    ///     OpenBlock | MalformedBlock | MalformedBracketInjection | Injection | Text)+
    fn template(&mut self, mode: Mode) -> PR<Vec<Node>> {
        let mut nodes: Vec<Node> = vec![];
        let mut matched = false;
        loop {
            if self.attempt(|p| p.comment())?.is_some() {
                matched = true;
                continue;
            }
            if let Some(n) = self.attempt(|p| p.translate())? {
                nodes.push(n);
                matched = true;
                continue;
            }
            if let Some(n) = self.attempt(|p| p.if_block(mode.body()))? {
                nodes.push(n);
                matched = true;
                continue;
            }
            if let Some(n) = self.attempt(|p| p.require())? {
                nodes.push(n);
                matched = true;
                continue;
            }
            if mode != Mode::CacheTpl {
                if let Some(n) = self.attempt(|p| p.cache_block())? {
                    if mode == Mode::Restricted {
                        return Err(self.exception(
                            "You cant have cache blocks nested within with, loop or control blocks that are within cache blocks",
                        ));
                    }
                    nodes.push(n);
                    matched = true;
                    continue;
                }
                if let Some(n) = self.attempt(|p| p.uncached_block(mode.body()))? {
                    if mode == Mode::Restricted {
                        return Err(self.exception(
                            "You cant have uncache blocks nested within with, loop or control blocks that are within cache blocks",
                        ));
                    }
                    nodes.push(n);
                    matched = true;
                    continue;
                }
            }
            if let Some(n) = self.attempt(|p| p.include())? {
                nodes.push(n);
                matched = true;
                continue;
            }
            if let Some(n) = self.attempt(|p| p.closed_block(mode.body()))? {
                nodes.push(n);
                matched = true;
                continue;
            }
            if let Some(n) = self.attempt(|p| p.open_block())? {
                nodes.push(n);
                matched = true;
                continue;
            }
            self.attempt(|p| p.malformed_block())?;
            if mode == Mode::Top {
                self.attempt(|p| p.mismatched_end_block())?;
            }
            self.attempt(|p| p.malformed_bracket_injection())?;
            if let Some(lk) = self.attempt(|p| p.injection())? {
                nodes.push(Node::Lookup(lk));
                matched = true;
                continue;
            }
            if let Some(t) = self.text() {
                match nodes.last_mut() {
                    Some(Node::Text(prev)) => prev.push_str(&t),
                    _ => nodes.push(Node::Text(t)),
                }
                matched = true;
                continue;
            }
            break;
        }
        Ok(if matched { Some(nodes) } else { None })
    }

    // ---------------------------------------------------------------- Lookups and arguments

    /// CallArguments: :Argument ( < "," < :Argument )* – default arguments are strings
    fn call_arguments(&mut self) -> PR<Vec<Arg>> {
        let Some(first) = self.argument()? else { return Ok(None) };
        let mut args = vec![first.as_string()];
        loop {
            let st = self.pos;
            self.ws();
            if self.lit(",") {
                self.ws();
                if let Some(a) = self.argument()? {
                    args.push(a.as_string());
                    continue;
                }
            }
            self.pos = st;
            break;
        }
        Ok(Some(args))
    }

    /// Call: Method:Word ( "(" < :CallArguments? > ")" )?
    fn call(&mut self) -> PR<Step> {
        let Some(name) = self.word() else { return Ok(None) };
        let st = self.pos;
        let mut args = None;
        if self.lit("(") {
            self.ws();
            let a = self.attempt(|p| p.call_arguments())?.unwrap_or_default();
            self.ws();
            if self.lit(")") {
                args = Some(a);
            } else {
                self.pos = st;
            }
        }
        Ok(Some(Step { name: name.to_ascii_lowercase(), orig: name.to_string(), args }))
    }

    /// Lookup: LookupStep ("." LookupStep)* "." LastLookupStep | LastLookupStep
    /// (LookupStep: :Call &"."). Returns the lookup and the method name of its first step.
    fn lookup(&mut self) -> PR<(Lookup, String)> {
        let st = self.pos;
        // the first alternative
        if let Some(first) = self.call()? {
            let name = self.s[st..].split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or("").to_string();
            if self.peek() == Some(b'.') {
                let mut steps = vec![first];
                loop {
                    let save = self.pos;
                    if self.lit(".") {
                        if let Some(c) = self.call()? {
                            if self.peek() == Some(b'.') {
                                steps.push(c);
                                continue;
                            }
                        }
                    }
                    self.pos = save;
                    break;
                }
                if self.lit(".") {
                    if let Some(last) = self.call()? {
                        steps.push(last);
                        return Ok(Some((Lookup { steps }, name)));
                    }
                }
            }
            // LastLookupStep
            self.pos = st;
            let last = self.call()?.expect("matched above");
            return Ok(Some((Lookup { steps: vec![last] }, name)));
        }
        Ok(None)
    }

    /// QuotedString: q:/['"]/ String:/ (\\\\ | \\. | [^$q\\])* / '$q' – the text between the quotes
    fn quoted_string(&mut self) -> Option<&'a str> {
        let q = match self.peek() {
            Some(q @ (b'\'' | b'"')) => q,
            _ => return None,
        };
        let st = self.pos;
        let mut i = self.pos + 1;
        loop {
            match self.b.get(i) {
                Some(b'\\') if matches!(self.b.get(i + 1), Some(c) if *c != b'\n') => i += 2,
                Some(b'\\') => break,
                Some(c) if *c == q => {
                    self.pos = i + 1;
                    return Some(&self.s[st + 1..i]);
                }
                Some(_) => i += 1,
                None => break,
            }
        }
        None
    }

    /// `/ (null)\b /i`, `/ (true|false)\b /i`
    fn keyword_ci(&mut self, kw: &str) -> bool {
        let end = self.pos + kw.len();
        if self.b.len() >= end && self.s.is_char_boundary(end) && self.s[self.pos..end].eq_ignore_ascii_case(kw) && !self.b.get(end).is_some_and(|c| is_word(*c)) {
            self.pos = end;
            true
        } else {
            false
        }
    }

    /// IntegerOrFloat: ( Sign )? ( Hexadecimal | Binary | Float | Octal | Decimal )
    fn integer_or_float(&mut self) -> Option<String> {
        let st = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let digits = |p: &mut Self, ok: fn(u8) -> bool| {
            let s = p.pos;
            while p.peek().is_some_and(ok) {
                p.pos += 1;
            }
            p.pos > s
        };
        let num_st = self.pos;
        // Hexadecimal: 0[xX][0-9a-fA-F]+
        if self.at("0x") || self.at("0X") {
            self.pos += 2;
            if digits(self, |c| c.is_ascii_hexdigit()) {
                return Some(self.s[st..self.pos].to_string());
            }
            self.pos = num_st;
        }
        // Binary: 0[bB][01]+
        if self.at("0b") || self.at("0B") {
            self.pos += 2;
            if digits(self, |c| c == b'0' || c == b'1') {
                return Some(self.s[st..self.pos].to_string());
            }
            self.pos = num_st;
        }
        // Float: [0-9]*\.?[0-9]+([eE][-+]?[0-9]+)? (Octal and Decimal never match where it does not)
        let int_st = self.pos;
        digits(self, |c| c.is_ascii_digit());
        let after_int = self.pos;
        let mut ok = false;
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if digits(self, |c| c.is_ascii_digit()) {
                ok = true;
            } else {
                self.pos = after_int;
            }
        }
        if !ok {
            // `[0-9]*` gives back its last digit to `[0-9]+`
            ok = after_int > int_st;
            self.pos = after_int;
        }
        if !ok {
            self.pos = st;
            return None;
        }
        let save = self.pos;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !digits(self, |c| c.is_ascii_digit()) {
                self.pos = save;
            }
        }
        Some(self.s[st..self.pos].to_string())
    }

    /// FreeString: /[^,)%!=><|&]+/
    fn free_string_len(&self, from: usize) -> usize {
        self.b[from..].iter().take_while(|c| !b",)%!=><|&".contains(c)).count()
    }

    /// Argument: :DollarMarkedLookup | :QuotedString | :Null | :Boolean | :IntegerOrFloat | :Lookup !(< FreeString) |
    ///     :FreeString
    fn argument(&mut self) -> PR<Arg> {
        let st = self.pos;
        if self.lit("$") {
            if let Some((lk, _)) = self.lookup()? {
                return Ok(Some(Arg::Lookup(lk)));
            }
            self.pos = st;
        }
        if let Some(s) = self.quoted_string() {
            return Ok(Some(Arg::Str(s.to_string())));
        }
        if self.keyword_ci("null") {
            return Ok(Some(Arg::Null));
        }
        if self.keyword_ci("true") {
            return Ok(Some(Arg::Bool(true)));
        }
        if self.keyword_ci("false") {
            return Ok(Some(Arg::Bool(false)));
        }
        if let Some(n) = self.integer_or_float() {
            return Ok(Some(Arg::Num(n)));
        }
        if let Some((lk, name)) = self.lookup()? {
            let after = self.pos;
            self.ws();
            let free = self.free_string_len(self.pos) > 0;
            self.pos = after;
            if !free {
                // Argument_Lookup(): one lookup step is 'default' (the check for its arguments never matches)
                return Ok(Some(if lk.steps.len() == 1 { Arg::Default(name, lk) } else { Arg::Lookup(lk) }));
            }
            self.pos = st;
        }
        let n = self.free_string_len(self.pos);
        if n > 0 {
            let s = &self.s[self.pos..self.pos + n];
            self.pos += n;
            return Ok(Some(Arg::Str(php_trim(s).to_string())));
        }
        Ok(None)
    }

    // ---------------------------------------------------------------- Injections and text

    /// Injection: BracketInjection | SimpleInjection
    fn injection(&mut self) -> PR<Lookup> {
        if self.lit("{$") {
            if let Some((lk, _)) = self.lookup()? {
                if self.lit("}") {
                    return Ok(Some(lk));
                }
            }
            return Ok(None);
        }
        if self.lit("$") {
            if let Some((lk, _)) = self.lookup()? {
                return Ok(Some(lk));
            }
        }
        Ok(None)
    }

    /// MalformedBracketInjection: "{$" :Lookup !( "}" )
    fn malformed_bracket_injection(&mut self) -> PR<()> {
        let st = self.pos;
        if self.lit("{$") && self.lookup()?.is_some() && !self.at("}") {
            let text = &self.s[st..self.pos];
            return Err(self.exception(&format!("Malformed bracket injection {text}. Perhaps you have forgotten the closing bracket (}})?")));
        }
        Ok(None)
    }

    /// Text: ( / [^<${\\]+ / | / (\\.) / | '<' !'%' | '$' !(/[A-Za-z_]/) | '{' !'$' | '{$' !(/[A-Za-z_]/) )+
    /// with Text__finalise()'s stripslashes()
    fn text(&mut self) -> Option<String> {
        let mut out = String::new();
        let st = self.pos;
        loop {
            let rest = &self.s[self.pos..];
            let run = rest.find(['<', '$', '{', '\\']).unwrap_or(rest.len());
            if run > 0 {
                out.push_str(&rest[..run]);
                self.pos += run;
                continue;
            }
            let next = self.b.get(self.pos + 1).copied();
            match self.peek() {
                Some(b'\\') if next.is_some_and(|c| c != b'\n') => {
                    let c = self.s[self.pos + 1..].chars().next().unwrap();
                    push_unescaped(&mut out, c);
                    self.pos += 1 + c.len_utf8();
                }
                Some(b'<') if next != Some(b'%') => {
                    out.push('<');
                    self.pos += 1;
                }
                Some(b'$') if !next.is_some_and(is_word_start) => {
                    out.push('$');
                    self.pos += 1;
                }
                Some(b'{') if next != Some(b'$') => {
                    out.push('{');
                    self.pos += 1;
                }
                Some(b'{') if !self.b.get(self.pos + 2).is_some_and(|c| is_word_start(*c)) => {
                    out.push_str("{$");
                    self.pos += 2;
                }
                _ => break,
            }
        }
        (self.pos > st).then_some(out)
    }

    // ---------------------------------------------------------------- Comments and translations

    /// Comment: EmptyComment | CommentWithContent
    fn comment(&mut self) -> PR<()> {
        if self.lit("<%----%>") {
            return Ok(Some(()));
        }
        if self.lit("<%--") {
            if let Some(end) = self.s[self.pos..].find("--%>").filter(|e| *e > 0) {
                self.pos += end + 4;
                return Ok(Some(()));
            }
        }
        Ok(None)
    }

    /// Translate: "<%t" < Entity < (Default:QuotedString)? < (!("is" "=") < "is" < Context:QuotedString)? <
    ///     (InjectionVariables)? > "%>"
    fn translate(&mut self) -> PR<Node> {
        if !self.lit("<%t") {
            return Ok(None);
        }
        self.ws();
        // Entity: / [A-Za-z_\\] [\w\.\\]* /
        if !matches!(self.peek(), Some(c) if is_word_start(c) || c == b'\\') {
            return Ok(None);
        }
        let st = self.pos;
        self.pos += 1;
        while matches!(self.peek(), Some(c) if is_word(c) || c == b'.' || c == b'\\') {
            self.pos += 1;
        }
        // the entity is emitted in a single-quoted PHP literal
        let key = self.s[st..self.pos].replace("\\\\", "\\");
        self.ws();
        let mut default = String::new();
        if let Some(s) = self.quoted_string() {
            default = unescape_quoted(s);
        }
        self.ws();
        let save = self.pos;
        let mut has_context = false;
        if !self.at("is=") {
            self.ws();
            if self.lit("is") {
                self.ws();
                has_context = self.quoted_string().is_some();
            }
        }
        if !has_context {
            self.pos = save;
        }
        self.ws();
        // InjectionVariables: (< InjectionName:Word "=" Argument)+
        let mut args = vec![];
        loop {
            let save = self.pos;
            self.ws();
            if let Some(name) = self.word() {
                if self.lit("=") {
                    if let Some(a) = self.argument()? {
                        args.push((name.to_string(), a.as_lookup()));
                        continue;
                    }
                }
            }
            self.pos = save;
            break;
        }
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Ok(Some(Node::Translate { key, default, args }))
    }

    // ---------------------------------------------------------------- If

    /// ComparisonOperator: "!=" | "==" | ">=" | ">" | "<=" | "<" | "="
    fn comparison_operator(&mut self) -> Option<CmpOp> {
        for (t, op) in [("!=", CmpOp::Ne), ("==", CmpOp::Eq), (">=", CmpOp::Ge), (">", CmpOp::Gt), ("<=", CmpOp::Le), ("<", CmpOp::Lt), ("=", CmpOp::Eq)] {
            if self.lit(t) {
                return Some(op);
            }
        }
        None
    }

    /// Comparison: Argument < ComparisonOperator > Argument
    fn comparison(&mut self) -> PR<Expr> {
        let Some(a) = self.argument()? else { return Ok(None) };
        self.ws();
        let Some(op) = self.comparison_operator() else { return Ok(None) };
        self.ws();
        let Some(b) = self.argument()? else { return Ok(None) };
        // Comparison_Argument(): a default first argument is a lookup, a later one a string
        Ok(Some(Expr::Cmp(a.as_lookup(), op, b.as_string())))
    }

    /// PresenceCheck: (Not:'not' <)? Argument
    fn presence_check(&mut self) -> PR<Expr> {
        let mut not = false;
        if self.lit("not") {
            self.ws();
            not = true;
        }
        let Some(a) = self.argument()? else { return Ok(None) };
        let e = Expr::Present(a.as_lookup());
        Ok(Some(if not { Expr::Not(Box::new(e)) } else { e }))
    }

    /// IfArgumentPortion: Comparison | PresenceCheck
    fn if_argument_portion(&mut self) -> PR<Expr> {
        if let Some(e) = self.attempt(|p| p.comparison())? {
            return Ok(Some(e));
        }
        self.attempt(|p| p.presence_check())
    }

    /// IfArgument: :IfArgumentPortion ( < :BooleanOperator < :IfArgumentPortion )* – PHP evaluates `&&` before `||`
    fn if_argument(&mut self) -> PR<Expr> {
        let Some(first) = self.if_argument_portion()? else { return Ok(None) };
        let mut ors: Vec<Expr> = vec![];
        let mut cur = first;
        loop {
            let save = self.pos;
            self.ws();
            let op = if self.lit("||") {
                Some(true)
            } else if self.lit("&&") {
                Some(false)
            } else {
                None
            };
            if let Some(is_or) = op {
                self.ws();
                if let Some(e) = self.if_argument_portion()? {
                    if is_or {
                        ors.push(std::mem::replace(&mut cur, e));
                    } else {
                        cur = Expr::And(Box::new(cur), Box::new(e));
                    }
                    continue;
                }
            }
            self.pos = save;
            break;
        }
        ors.push(cur);
        let mut it = ors.into_iter();
        let mut e = it.next().unwrap();
        for r in it {
            e = Expr::Or(Box::new(e), Box::new(r));
        }
        Ok(Some(e))
    }

    /// `'<%' < 'kw' [ :IfArgument > '%>' Template:$TemplateMatcher?` (IfPart / ElseIfPart)
    fn if_part(&mut self, kw: &str, body: Mode) -> PR<(Expr, Vec<Node>)> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !self.lit(kw) || !self.ws() {
            return Ok(None);
        }
        let Some(e) = self.if_argument()? else { return Ok(None) };
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        let nodes = self.attempt(|p| p.template(body))?.unwrap_or_default();
        Ok(Some((e, nodes)))
    }

    /// `'<%' < 'kw' > '%>'`
    fn simple_tag(&mut self, kw: &str) -> bool {
        let st = self.pos;
        if self.lit("<%") {
            self.ws();
            if self.lit(kw) {
                self.ws();
                if self.lit("%>") {
                    return true;
                }
            }
        }
        self.pos = st;
        false
    }

    /// If: IfPart ElseIfPart* ElsePart? '<%' < 'end_if' > '%>'
    fn if_block(&mut self, body: Mode) -> PR<Node> {
        let Some(first) = self.if_part("if", body)? else { return Ok(None) };
        let mut branches = vec![first];
        while let Some(b) = self.attempt(|p| p.if_part("else_if", body))? {
            branches.push(b);
        }
        let mut else_nodes = None;
        if self.simple_tag("else") {
            else_nodes = Some(self.attempt(|p| p.template(body))?.unwrap_or_default());
        }
        if !self.simple_tag("end_if") {
            return Ok(None);
        }
        Ok(Some(Node::If(branches, else_nodes)))
    }

    // ---------------------------------------------------------------- Require and include

    /// Require: '<%' < 'require' [ Call:(Method:Word "(" < :CallArguments > ")") > '%>'
    fn require(&mut self) -> PR<Node> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !self.lit("require") || !self.ws() {
            return Ok(None);
        }
        let Some(method) = self.word() else { return Ok(None) };
        if !self.lit("(") {
            return Ok(None);
        }
        self.ws();
        let Some(args) = self.call_arguments()? else { return Ok(None) };
        self.ws();
        if !self.lit(")") {
            return Ok(None);
        }
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Ok(Some(Node::Require(method.to_ascii_lowercase(), args)))
    }

    /// NamedArgument: Name:Word "=" Value:Argument
    fn named_argument(&mut self) -> PR<(String, Arg)> {
        let Some(name) = self.word() else { return Ok(None) };
        if !self.lit("=") {
            return Ok(None);
        }
        let Some(v) = self.argument()? else { return Ok(None) };
        Ok(Some((name.to_ascii_lowercase(), v.as_string())))
    }

    /// Include: "<%" < "include" < Template:NamespacedWord < (NamedArgument ( < "," < NamedArgument )*)? > "%>"
    fn include(&mut self) -> PR<Node> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !self.lit("include") {
            return Ok(None);
        }
        self.ws();
        // NamespacedWord: / [A-Za-z_\/\\] [A-Za-z0-9_\/\\]* /
        if !matches!(self.peek(), Some(c) if is_word_start(c) || c == b'/' || c == b'\\') {
            return Ok(None);
        }
        let st = self.pos;
        while matches!(self.peek(), Some(c) if is_word(c) || c == b'/' || c == b'\\') {
            self.pos += 1;
        }
        let name = self.s[st..self.pos].replace("\\\\", "\\");
        self.ws();
        let mut args = vec![];
        if let Some(a) = self.attempt(|p| p.named_argument())? {
            args.push(a);
            loop {
                let save = self.pos;
                self.ws();
                if self.lit(",") {
                    self.ws();
                    if let Some(a) = self.attempt(|p| p.named_argument())? {
                        args.push(a);
                        continue;
                    }
                }
                self.pos = save;
                break;
            }
        }
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Ok(Some(Node::Include(name, args)))
    }

    // ---------------------------------------------------------------- Cache blocks

    /// CacheBlockArgument: !( "if " | "unless " ) ( :DollarMarkedLookup | :QuotedString | :Lookup )
    fn cache_block_argument(&mut self) -> PR<Arg> {
        if self.at("if ") || self.at("unless ") {
            return Ok(None);
        }
        let st = self.pos;
        if self.lit("$") {
            if let Some((lk, _)) = self.lookup()? {
                return Ok(Some(Arg::Lookup(lk)));
            }
            self.pos = st;
        }
        if let Some(s) = self.quoted_string() {
            return Ok(Some(Arg::Str(s.to_string())));
        }
        Ok(self.lookup()?.map(|(lk, _)| Arg::Lookup(lk)))
    }

    /// CacheBlockArguments: CacheBlockArgument ( < "," < CacheBlockArgument )*
    fn cache_block_arguments(&mut self) -> PR<Vec<Arg>> {
        let Some(first) = self.cache_block_argument()? else { return Ok(None) };
        let mut args = vec![first];
        loop {
            let save = self.pos;
            self.ws();
            if self.lit(",") {
                self.ws();
                if let Some(a) = self.attempt(|p| p.cache_block_argument())? {
                    args.push(a);
                    continue;
                }
            }
            self.pos = save;
            break;
        }
        Ok(Some(args))
    }

    /// `< (CacheBlockArguments)? ( < Conditional:("if"|"unless") > Condition:IfArgument )? > '%>'`
    fn cache_block_head(&mut self) -> PR<(Vec<Arg>, Option<(bool, Expr)>)> {
        self.ws();
        let args = self.attempt(|p| p.cache_block_arguments())?.unwrap_or_default();
        let save = self.pos;
        self.ws();
        let mut cond = None;
        let is_if = if self.lit("if") {
            Some(true)
        } else if self.lit("unless") {
            Some(false)
        } else {
            None
        };
        if let Some(is_if) = is_if {
            self.ws();
            if let Some(e) = self.attempt(|p| p.if_argument())? {
                cond = Some((is_if, e));
            }
        }
        if cond.is_none() {
            self.pos = save;
        }
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Ok(Some((args, cond)))
    }

    /// `'<%' < 'end_' ("uncached"|"cached"|"cacheblock") > '%>'`
    fn cache_end_tag(&mut self) -> bool {
        let st = self.pos;
        if self.lit("<%") {
            self.ws();
            if self.lit("end_") && (self.lit("uncached") || self.lit("cached") || self.lit("cacheblock")) {
                self.ws();
                if self.lit("%>") {
                    return true;
                }
            }
        }
        self.pos = st;
        false
    }

    /// UncachedBlock: '<%' < "uncached" < CacheBlockArguments? ( < Conditional:("if"|"unless") > Condition:IfArgument )?
    ///     > '%>' Template:$TemplateMatcher? '<%' < 'end_' ("uncached"|"cached"|"cacheblock") > '%>'
    fn uncached_block(&mut self, body: Mode) -> PR<Node> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !self.lit("uncached") {
            return Ok(None);
        }
        if self.cache_block_head()?.is_none() {
            return Ok(None);
        }
        let nodes = self.attempt(|p| p.template(body))?.unwrap_or_default();
        if !self.cache_end_tag() {
            return Ok(None);
        }
        Ok(Some(Node::Block(nodes)))
    }

    /// CacheBlock: '<%' < CacheTag:("cached"|"cacheblock") < (CacheBlockArguments)? ( < Conditional:("if"|"unless") >
    ///     Condition:IfArgument )? > '%>' (CacheBlock | UncachedBlock | CacheBlockTemplate)*
    ///     '<%' < 'end_' ("cached"|"uncached"|"cacheblock") > '%>'
    fn cache_block(&mut self) -> PR<Node> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !(self.lit("cached") || self.lit("cacheblock")) {
            return Ok(None);
        }
        let Some((args, cond)) = self.cache_block_head()? else { return Ok(None) };
        let mut parts = vec![];
        let mut index = 0;
        loop {
            if let Some(n) = self.attempt(|p| p.cache_block())? {
                parts.push(CachePart::Nested(n));
                continue;
            }
            if let Some(n) = self.attempt(|p| p.uncached_block(Mode::Normal))? {
                parts.push(CachePart::Nested(n));
                continue;
            }
            let st = self.pos;
            if let Some(nodes) = self.attempt(|p| p.template(Mode::CacheTpl))? {
                index += 1;
                parts.push(CachePart::Template(nodes, sha1_hex(&self.s[st..self.pos]), index));
                continue;
            }
            break;
        }
        if !self.cache_end_tag() {
            return Ok(None);
        }
        Ok(Some(Node::Cached(CacheBlock { args, cond, parts })))
    }

    // ---------------------------------------------------------------- Generic blocks

    /// NotBlockTag: "end_" | (("if" | "else_if" | "else" | "require" | "cached" | "uncached" | "cacheblock" | "include")])
    fn not_block_tag(&mut self) -> bool {
        let st = self.pos;
        let r = self.at("end_")
            || ["if", "else_if", "else", "require", "cached", "uncached", "cacheblock", "include"].iter().any(|kw| {
                self.pos = st;
                self.lit(kw) && self.ws()
            });
        self.pos = st;
        r
    }

    /// BlockArguments: :Argument ( < "," < :Argument)*
    fn block_arguments(&mut self) -> PR<Vec<Arg>> {
        let Some(first) = self.argument()? else { return Ok(None) };
        let mut args = vec![first];
        loop {
            let save = self.pos;
            self.ws();
            if self.lit(",") {
                self.ws();
                if let Some(a) = self.argument()? {
                    args.push(a);
                    continue;
                }
            }
            self.pos = save;
            break;
        }
        Ok(Some(args))
    }

    /// `'<%' < !NotBlockTag BlockName:Word ( [ :BlockArguments ] )? > '%>'` (the head of ClosedBlock / OpenBlock)
    fn block_head(&mut self) -> PR<(&'a str, Vec<Arg>)> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if self.not_block_tag() {
            return Ok(None);
        }
        let Some(name) = self.word() else { return Ok(None) };
        let args = self.attempt(|p| {
            if !p.ws() {
                return Ok(None);
            }
            let Some(a) = p.block_arguments()? else { return Ok(None) };
            Ok(if p.ws() { Some(a) } else { None })
        })?;
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Ok(Some((name, args.unwrap_or_default())))
    }

    /// ClosedBlock: '<%' < !NotBlockTag BlockName:Word ( [ :BlockArguments ] )? > Zap:'%>' Template:$TemplateMatcher?
    ///     '<%' < 'end_' '$BlockName' > '%>'
    fn closed_block(&mut self, body: Mode) -> PR<Node> {
        let Some((name, args)) = self.block_head()? else { return Ok(None) };
        let nodes = self.attempt(|p| p.template(body))?.unwrap_or_default();
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !(self.lit("end_") && self.lit(name)) {
            return Ok(None);
        }
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        // ClosedBlock__finalise(): ClosedBlock_Handle_<name> (PHP method names ignore case), then closedBlocks
        match name.to_ascii_lowercase().as_str() {
            "loop" => {
                if args.len() > 1 {
                    return Err(self.exception("Too many arguments in control block. Must be one or noarguments only."));
                }
                match args.into_iter().next() {
                    None => Ok(Some(Node::Loop(None, nodes))),
                    Some(a) if a.is_string_mode() => Err(self.exception("Control block cant take string as argument.")),
                    Some(a) => Ok(Some(Node::Loop(Some(arg_lookup(a)), nodes))),
                }
            }
            "with" => {
                if args.len() != 1 {
                    return Err(self.exception("Either no or too many arguments in with block. Must be one argument only."));
                }
                let a = args.into_iter().next().unwrap();
                if a.is_string_mode() {
                    return Err(self.exception("Control block cant take string as argument."));
                }
                Ok(Some(Node::With(arg_lookup(a), nodes)))
            }
            _ => match self.cfg.closed_blocks.get(name) {
                Some(h) => {
                    h.validate(&args).map_err(|m| self.exception(&m))?;
                    Ok(Some(Node::Custom { handler: BlockHandler(h.clone()), args, body: Some(nodes) }))
                }
                None => Err(self.exception(&format!(
                    "Unknown closed block \"{name}\" encountered. Perhaps you are not supposed to close this block, or have mis-spelled it?"
                ))),
            },
        }
    }

    /// OpenBlock: '<%' < !NotBlockTag BlockName:Word ( [ :BlockArguments ] )? > '%>'
    fn open_block(&mut self) -> PR<Node> {
        let Some((name, args)) = self.block_head()? else { return Ok(None) };
        match name.to_ascii_lowercase().as_str() {
            "base_tag" => {
                if !args.is_empty() {
                    return Err(self.exception("Base_tag takes no arguments"));
                }
                Ok(Some(Node::BaseTag))
            }
            "current_page" => {
                if !args.is_empty() {
                    return Err(self.exception("Current_page takes no arguments"));
                }
                Ok(Some(Node::CurrentPage))
            }
            _ => match self.cfg.open_blocks.get(name) {
                Some(h) => {
                    h.validate(&args).map_err(|m| self.exception(&m))?;
                    Ok(Some(Node::Custom { handler: BlockHandler(h.clone()), args, body: None }))
                }
                None => Err(self.exception(&format!(
                    "Unknown open block \"{name}\" encountered. Perhaps you missed  the closing tag or have mis-spelled it?"
                ))),
            },
        }
    }

    /// MismatchedEndBlock: '<%' < 'end_' :Word > '%>'
    fn mismatched_end_block(&mut self) -> PR<()> {
        if !self.lit("<%") {
            return Ok(None);
        }
        self.ws();
        if !self.lit("end_") {
            return Ok(None);
        }
        let Some(w) = self.word() else { return Ok(None) };
        self.ws();
        if !self.lit("%>") {
            return Ok(None);
        }
        Err(self.exception(&format!("Unexpected close tag end_{w} encountered. Perhaps you have mis-nested blocks, or have mis-spelled a tag?")))
    }

    /// MalformedBlock: MalformedOpenTag | MalformedCloseTag
    fn malformed_block(&mut self) -> PR<()> {
        // MalformedOpenTag: '<%' < !NotBlockTag Tag:Word !( ( [ :BlockArguments ] )? > '%>' )
        let st = self.pos;
        if self.lit("<%") {
            self.ws();
            if !self.not_block_tag() {
                if let Some(tag) = self.word() {
                    let after = self.pos;
                    let ok = self
                        .attempt(|p| {
                            p.attempt(|p| {
                                if !p.ws() {
                                    return Ok(None);
                                }
                                let Some(_) = p.block_arguments()? else { return Ok(None) };
                                Ok(if p.ws() { Some(()) } else { None })
                            })?;
                            p.ws();
                            Ok(if p.lit("%>") { Some(()) } else { None })
                        })?
                        .is_some();
                    self.pos = after;
                    if !ok {
                        return Err(self.exception(&format!("Malformed opening block tag {tag}. Perhaps you have tried to use operators?")));
                    }
                }
            }
        }
        self.pos = st;
        // MalformedCloseTag: '<%' < Tag:('end_' :Word ) !( > '%>' )
        if self.lit("<%") {
            self.ws();
            let tag_st = self.pos;
            if self.lit("end_") && self.word().is_some() {
                let tag = &self.s[tag_st..self.pos];
                let after = self.pos;
                self.ws();
                let ok = self.at("%>");
                self.pos = after;
                if !ok {
                    return Err(self.exception(&format!("Malformed closing block tag {tag}. Perhaps you have tried to pass an argument to one?")));
                }
            }
        }
        Ok(None)
    }
}

/// The lookup of a loop / with argument (`lookup_php` of a default argument)
fn arg_lookup(a: Arg) -> Lookup {
    match a {
        Arg::Lookup(lk) | Arg::Default(_, lk) => lk,
        _ => Lookup { steps: vec![] },
    }
}

/// PHP trim() (" \t\n\r\0\x0B")
pub(crate) fn php_trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B'))
}

/// getQuotedStringAsPhpLiteral(): the backslash escapes of a quoted string decoded (`\x` is `x`)
pub(crate) fn unescape_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('\n') => {
                    out.push('\\');
                    out.push('\n');
                }
                Some(n) => out.push(n),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}
