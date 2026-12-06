//! Port of the libxml2 2.10.3 HTML parser (HTMLparser.c) together with the default SAX2
//! tree builder (SAX2.c), as PHP's DOMDocument::loadHTML runs them: a memory parser
//! context, no recovery, htmlParseDocument.
//!
//! The input of HTMLPurifier_Lexer_DOMLex is always valid UTF-8 and starts with a meta
//! element declaring utf-8, so the encoding switch of libxml2 reduces to "decode as UTF-8".
//! Parser errors are muted by DOMLex; they are kept here only where they change state.

use super::chvalid::*;
use super::tables::{HTML40_ELEMENT_TABLE, HTML40_ENTITIES_TABLE, HTML_START_CLOSE};
use super::tree::{Document, NodeId, NodeType, Parent};
use std::cmp::Ordering;

/// HTML_PARSER_BIG_BUFFER_SIZE
const BIG_BUFFER_SIZE: usize = 1000;
/// HTML_PARSER_BUFFER_SIZE
const BUFFER_SIZE: usize = 100;
/// xmlParserMaxDepth
const MAX_DEPTH: usize = 256;
/// XML_MAX_TEXT_LENGTH
const MAX_TEXT_LENGTH: usize = 10_000_000;

/// HTML_PARSE_NOIMPLIED is never set by loadHTML; htmlOmittedDefaultValue is 1.
const OMITTED_DEFAULT_VALUE: bool = true;

/// libxml options of DOMDocument::loadHTML that the parser honours.
pub(crate) const PARSE_NOBLANKS: u32 = 1 << 8;
pub(crate) const PARSE_HUGE: u32 = 1 << 19;

static ALLOW_PCDATA: &[&str] = &[
    "a", "abbr", "acronym", "address", "applet", "b", "bdo", "big", "blockquote", "body", "button", "caption",
    "center", "cite", "code", "dd", "del", "dfn", "div", "dt", "em", "font", "form", "h1", "h2", "h3", "h4", "h5",
    "h6", "i", "iframe", "ins", "kbd", "label", "legend", "li", "noframes", "noscript", "object", "p", "pre",
    "q", "s", "samp", "small", "span", "strike", "strong", "td", "th", "tt", "u", "var",
];

static NO_CONTENT_ELEMENTS: &[&str] = &["html", "head"];

static END_PRIORITY: &[(&str, i32)] = &[
    ("div", 150),
    ("td", 160),
    ("th", 160),
    ("tr", 170),
    ("thead", 180),
    ("tbody", 180),
    ("tfoot", 180),
    ("table", 190),
    ("head", 200),
    ("body", 200),
    ("html", 220),
];

/// htmlBooleanAttrs (HTMLtree.c)
static BOOLEAN_ATTRS: &[&str] = &[
    "checked", "compact", "declare", "defer", "disabled", "ismap", "multiple", "nohref", "noresize", "noshade",
    "nowrap", "readonly", "selected",
];

fn str_eq(a: Option<&str>, b: Option<&str>) -> bool {
    // xmlStrEqual: two NULLs are equal
    a == b
}

fn ascii_casecmp(a: &str, b: &str) -> Ordering {
    let a = a.bytes().map(|c| c.to_ascii_lowercase());
    let b = b.bytes().map(|c| c.to_ascii_lowercase());
    a.cmp(b)
}

/// htmlTagLookup: returns `empty` of the element, None for an unknown tag.
fn tag_lookup_empty(tag: &str) -> Option<bool> {
    HTML40_ELEMENT_TABLE
        .binary_search_by(|e| ascii_casecmp(e.0, tag))
        .ok()
        .map(|i| HTML40_ELEMENT_TABLE[i].4 != 0)
}

/// htmlGetEndPriority
fn get_end_priority(name: &str) -> i32 {
    END_PRIORITY.iter().find(|e| e.0 == name).map(|e| e.1).unwrap_or(100)
}

/// htmlCheckAutoClose
fn check_auto_close(newtag: &str, oldtag: &str) -> bool {
    HTML_START_CLOSE.binary_search_by(|e| e.0.cmp(oldtag).then(e.1.cmp(newtag))).is_ok()
}

/// htmlEntityLookup
fn entity_lookup(name: &str) -> Option<u32> {
    HTML40_ENTITIES_TABLE.iter().find(|e| e.1 == name).map(|e| e.0)
}

/// htmlIsBooleanAttr
fn is_boolean_attr(name: &str) -> bool {
    BOOLEAN_ATTRS.iter().any(|a| a.eq_ignore_ascii_case(name))
}

/// The UTF-8 encoding of a code point as libxml2 writes it (the bits loops of the parser).
fn push_utf8(out: &mut Vec<u8>, c: u32) {
    let bits: i32;
    if c < 0x80 {
        out.push(c as u8);
        bits = -6;
    } else if c < 0x800 {
        out.push((((c >> 6) & 0x1F) | 0xC0) as u8);
        bits = 0;
    } else if c < 0x10000 {
        out.push((((c >> 12) & 0x0F) | 0xE0) as u8);
        bits = 6;
    } else {
        out.push((((c >> 18) & 0x07) | 0xF0) as u8);
        bits = 12;
    }
    let mut b = bits;
    while b >= 0 {
        out.push((((c >> b) & 0x3F) | 0x80) as u8);
        b -= 6;
    }
}

fn bytes_to_string(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// xmlSplitQName as the SAX2 start element handler uses it: the local name.
fn split_qname_local(name: &str) -> String {
    let b = name.as_bytes();
    if b.first() == Some(&b':') {
        return name.to_string();
    }
    let Some(pos) = b.iter().position(|&c| c == b':') else {
        return name.to_string();
    };
    if pos + 1 == b.len() {
        // "prefix:" is kept whole
        return name.to_string();
    }
    name[pos + 1..].to_string()
}

/// htmlParserCtxt with the SAX2 tree builder state.
pub(crate) struct HtmlParserCtxt<'a> {
    input: &'a [u8],
    cur: usize,
    /// ctxt->charset == XML_CHAR_ENCODING_UTF8
    charset_utf8: bool,
    /// ctxt->input->encoding
    input_encoding: Option<String>,
    eof: bool,
    disable_sax: bool,
    well_formed: bool,
    keep_blanks: bool,
    recovery: bool,
    huge: bool,
    html: i32,
    depth: i32,
    name_tab: Vec<String>,
    node_tab: Vec<NodeId>,
    pub(crate) doc: Document,
}

impl<'a> HtmlParserCtxt<'a> {
    /// htmlCreateMemoryParserCtxt + htmlCtxtUseOptions (when options != 0).
    pub(crate) fn new(input: &'a [u8], options: u32) -> Self {
        HtmlParserCtxt {
            input,
            cur: 0,
            charset_utf8: false,
            input_encoding: None,
            eof: false,
            disable_sax: false,
            well_formed: true,
            keep_blanks: options & PARSE_NOBLANKS == 0,
            recovery: false,
            huge: options & PARSE_HUGE != 0,
            html: 1,
            depth: 0,
            name_tab: Vec::new(),
            node_tab: Vec::new(),
            doc: Document::default(),
        }
    }

    // ------------------------------------------------------------------
    // Input macros
    // ------------------------------------------------------------------

    /// CUR / RAW
    fn cur_b(&self) -> u8 {
        self.input.get(self.cur).copied().unwrap_or(0)
    }

    /// NXT(n)
    fn nxt(&self, n: usize) -> u8 {
        self.input.get(self.cur + n).copied().unwrap_or(0)
    }

    /// UPP(n)
    fn upp(&self, n: usize) -> u8 {
        self.nxt(n).to_ascii_uppercase()
    }

    /// SKIP(n)
    fn skip(&mut self, n: usize) {
        self.cur = (self.cur + n).min(self.input.len());
    }

    /// NEXTL(l)
    fn nextl(&mut self, l: usize) {
        self.skip(l);
    }

    /// The length of the UTF-8 sequence at the cursor (1 for an invalid one).
    fn utf8_len(&self) -> usize {
        let c = self.cur_b();
        let len = if c < 0x80 {
            1
        } else if c & 0xE0 == 0xC0 {
            2
        } else if c & 0xF0 == 0xE0 {
            3
        } else if c & 0xF8 == 0xF0 {
            4
        } else {
            1
        };
        if self.cur + len > self.input.len()
            || self.input[self.cur + 1..self.cur + len].iter().any(|&b| b & 0xC0 != 0x80)
        {
            1
        } else {
            len
        }
    }

    /// NEXT (xmlNextChar)
    fn next(&mut self) {
        if self.eof || self.cur >= self.input.len() {
            return;
        }
        if self.charset_utf8 {
            let l = self.utf8_len();
            self.skip(l);
        } else {
            self.skip(1);
        }
    }

    /// SKIP_BLANKS (htmlSkipBlankChars)
    fn skip_blanks(&mut self) -> usize {
        let mut res = 0;
        while is_blank_ch(self.cur_b() as u32) {
            self.cur += 1;
            res += 1;
        }
        res
    }

    /// CUR_CHAR(l) (htmlCurrentChar)
    fn current_char(&mut self) -> (u32, usize) {
        if self.eof {
            return (0, 0);
        }
        let c = self.cur_b();
        if !self.charset_utf8 {
            if c < 0x80 {
                if c == 0 && self.cur < self.input.len() {
                    return (b' ' as u32, 1);
                }
                return (c as u32, 1);
            }
            // htmlFindEncoding finds the utf-8 meta of the wrapper ahead: switch to UTF-8.
            self.charset_utf8 = true;
        }
        if c & 0x80 != 0 {
            let l = self.utf8_len();
            if l == 1 {
                // Not proper UTF-8: libxml2 would switch to ISO-8859-1. The input is valid UTF-8.
                return (c as u32, 1);
            }
            let s = &self.input[self.cur..self.cur + l];
            let val = match l {
                2 => ((s[0] as u32 & 0x1f) << 6) | (s[1] as u32 & 0x3f),
                3 => ((s[0] as u32 & 0xf) << 12) | ((s[1] as u32 & 0x3f) << 6) | (s[2] as u32 & 0x3f),
                _ => {
                    ((s[0] as u32 & 0x7) << 18)
                        | ((s[1] as u32 & 0x3f) << 12)
                        | ((s[2] as u32 & 0x3f) << 6)
                        | (s[3] as u32 & 0x3f)
                }
            };
            (val, l)
        } else {
            if c == 0 && self.cur < self.input.len() {
                return (b' ' as u32, 1);
            }
            (c as u32, 1)
        }
    }

    /// COPY_BUF
    fn copy_buf(buf: &mut Vec<u8>, c: u32) {
        if let Some(ch) = char::from_u32(c) {
            let mut tmp = [0u8; 4];
            buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
        } else {
            push_utf8(buf, c);
        }
    }

    fn parse_err(&mut self) {
        self.well_formed = false;
    }

    /// xmlHaltParser
    fn halt_parser(&mut self) {
        self.eof = true;
        self.disable_sax = true;
        self.input = b"";
        self.cur = 0;
    }

    /// ctxt->name
    fn name(&self) -> Option<&str> {
        self.name_tab.last().map(|s| s.as_str())
    }

    fn name_owned(&self) -> Option<String> {
        self.name_tab.last().cloned()
    }

    // ------------------------------------------------------------------
    // Name stack
    // ------------------------------------------------------------------

    /// htmlnamePush
    fn name_push(&mut self, value: &str) {
        if self.html < 3 && value == "head" {
            self.html = 3;
        }
        if self.html < 10 && value == "body" {
            self.html = 10;
        }
        self.name_tab.push(value.to_string());
    }

    /// htmlnamePop
    fn name_pop(&mut self) -> Option<String> {
        self.name_tab.pop()
    }

    // ------------------------------------------------------------------
    // SAX2 tree builder
    // ------------------------------------------------------------------

    /// ctxt->node
    fn node(&self) -> Option<NodeId> {
        self.node_tab.last().copied()
    }

    /// nodePush
    fn node_push(&mut self, value: NodeId) -> bool {
        if self.node_tab.len() > MAX_DEPTH && !self.huge {
            // "Excessive depth in document: 256 use XML_PARSE_HUGE option"
            self.parse_err();
            self.halt_parser();
            return false;
        }
        self.node_tab.push(value);
        true
    }

    /// nodePop
    fn node_pop(&mut self) -> Option<NodeId> {
        self.node_tab.pop()
    }

    /// xmlSAX2StartElement
    fn sax_start_element(&mut self, fullname: &str, atts: Option<&[(String, Option<String>)]>) {
        let mut parent = self.node().map(Parent::Node);
        let name = split_qname_local(fullname);
        let ret = self.doc.new_element(name);
        if self.doc.children.is_empty() {
            self.doc.add_child(Parent::Document, ret);
        } else if parent.is_none() {
            parent = Some(Parent::Node(self.doc.children[0]));
        }
        if !self.node_push(ret) {
            self.doc.unlink(ret);
            return;
        }
        if let Some(Parent::Node(p)) = parent {
            if self.doc.node(p).node_type == NodeType::Element {
                self.doc.add_child(Parent::Node(p), ret);
            } else {
                self.doc.add_sibling(p, ret);
            }
        }
        if let Some(atts) = atts {
            for (att, value) in atts {
                self.sax_attribute_internal(att, value.as_deref());
            }
        }
    }

    /// xmlSAX2AttributeInternal (HTML)
    fn sax_attribute_internal(&mut self, fullname: &str, value: Option<&str>) {
        let value = if value.is_none() && is_boolean_attr(fullname) {
            Some(fullname.to_string())
        } else {
            value.map(|v| v.to_string())
        };
        if let Some(node) = self.node() {
            self.doc.new_prop(node, fullname.to_string(), value);
        }
    }

    /// xmlSAX2EndElement
    fn sax_end_element(&mut self) {
        self.node_pop();
    }

    /// xmlSAX2Text
    fn sax_text(&mut self, ch: &[u8], node_type: NodeType) {
        let Some(node) = self.node() else {
            return;
        };
        let text = bytes_to_string(ch);
        match self.doc.last_child(node) {
            None => {
                let child = if node_type == NodeType::Text {
                    self.doc.new_text(text)
                } else {
                    self.doc.new_cdata_block(text)
                };
                self.doc.add_child(Parent::Node(node), child);
            }
            Some(last) => {
                if self.doc.node(last).node_type == node_type {
                    let len = self.doc.node(last).content.as_ref().map(|c| c.len()).unwrap_or(0);
                    if len + ch.len() > MAX_TEXT_LENGTH && !self.huge {
                        // "xmlSAX2Characters: huge text node"
                        return;
                    }
                    self.doc.content_mut(last).push_str(&text);
                } else {
                    let child = if node_type == NodeType::Text {
                        self.doc.new_text(text)
                    } else {
                        self.doc.new_cdata_block(text)
                    };
                    self.doc.add_child(Parent::Node(node), child);
                }
            }
        }
    }

    /// xmlSAX2Characters
    fn sax_characters(&mut self, ch: &[u8]) {
        self.sax_text(ch, NodeType::Text);
    }

    /// xmlSAX2CDataBlock
    fn sax_cdata_block(&mut self, ch: &[u8]) {
        self.sax_text(ch, NodeType::CDataSection);
    }

    fn add_misc(&mut self, ret: NodeId) {
        match self.node() {
            None => {
                self.doc.add_child(Parent::Document, ret);
            }
            Some(parent) => {
                if self.doc.node(parent).node_type == NodeType::Element {
                    self.doc.add_child(Parent::Node(parent), ret);
                } else {
                    self.doc.add_sibling(parent, ret);
                }
            }
        }
    }

    /// xmlSAX2Comment
    fn sax_comment(&mut self, value: &[u8]) {
        let ret = self.doc.new_comment(bytes_to_string(value));
        self.add_misc(ret);
    }

    /// xmlSAX2ProcessingInstruction
    fn sax_processing_instruction(&mut self, target: &str, data: Option<&[u8]>) {
        let ret = self.doc.new_pi(target.to_string(), data.map(bytes_to_string));
        self.add_misc(ret);
    }

    /// xmlSAX2InternalSubset (HTML)
    fn sax_internal_subset(&mut self, name: Option<String>, external_id: Option<String>, uri: Option<String>) {
        if self.doc.get_int_subset().is_some() {
            return;
        }
        self.doc.create_int_subset(name, external_id, uri);
    }

    // ------------------------------------------------------------------
    // Auto close / implied elements
    // ------------------------------------------------------------------

    /// htmlAutoCloseOnClose
    fn auto_close_on_close(&mut self, newtag: &str) {
        let priority = get_end_priority(newtag);
        let mut i = self.name_tab.len() as isize - 1;
        while i >= 0 {
            if newtag == self.name_tab[i as usize] {
                break;
            }
            if get_end_priority(&self.name_tab[i as usize]) > priority {
                return;
            }
            i -= 1;
        }
        if i < 0 {
            return;
        }
        while self.name() != Some(newtag) {
            // "Opening and ending tag mismatch" for endTag == 3
            self.sax_end_element();
            self.name_pop();
        }
    }

    /// htmlAutoCloseOnEnd
    fn auto_close_on_end(&mut self) {
        while !self.name_tab.is_empty() {
            self.sax_end_element();
            self.name_pop();
        }
    }

    /// htmlAutoClose
    fn auto_close(&mut self, newtag: Option<&str>) {
        while let (Some(n), Some(old)) = (newtag, self.name()) {
            if !check_auto_close(n, old) {
                break;
            }
            self.sax_end_element();
            self.name_pop();
        }
        if newtag.is_none() {
            self.auto_close_on_end();
        }
    }

    /// htmlCheckImplied
    fn check_implied(&mut self, newtag: &str) {
        if !OMITTED_DEFAULT_VALUE {
            return;
        }
        if newtag == "html" {
            return;
        }
        if self.name_tab.is_empty() {
            self.name_push("html");
            self.sax_start_element("html", None);
        }
        if newtag == "body" || newtag == "head" {
            return;
        }
        if self.name_tab.len() <= 1
            && matches!(newtag, "script" | "style" | "meta" | "link" | "title" | "base")
        {
            if self.html >= 3 {
                return;
            }
            self.name_push("head");
            self.sax_start_element("head", None);
        } else if newtag != "noframes" && newtag != "frame" && newtag != "frameset" {
            if self.html >= 10 {
                return;
            }
            if self.name_tab.iter().any(|n| n == "body" || n == "head") {
                return;
            }
            self.name_push("body");
            self.sax_start_element("body", None);
        }
    }

    /// htmlCheckParagraph
    fn check_paragraph(&mut self) -> i32 {
        let Some(tag) = self.name_owned() else {
            self.auto_close(Some("p"));
            self.check_implied("p");
            self.name_push("p");
            self.sax_start_element("p", None);
            return 1;
        };
        if !OMITTED_DEFAULT_VALUE {
            return 0;
        }
        if NO_CONTENT_ELEMENTS.contains(&tag.as_str()) {
            self.auto_close(Some("p"));
            self.check_implied("p");
            self.name_push("p");
            self.sax_start_element("p", None);
            return 1;
        }
        0
    }

    /// areBlanks
    fn are_blanks(&self, s: &[u8]) -> bool {
        if !s.iter().all(|&c| is_blank_ch(c as u32)) {
            return false;
        }
        if self.cur_b() == 0 {
            return true;
        }
        if self.cur_b() != b'<' {
            return false;
        }
        let Some(name) = self.name() else {
            return true;
        };
        if name == "html" || name == "head" {
            return true;
        }
        if name == "body" {
            if let Some(dtd) = self.doc.get_int_subset() {
                if let Some(ext) = &self.doc.node(dtd).external_id {
                    if ext.eq_ignore_ascii_case("-//W3C//DTD HTML 4.01//EN")
                        || ext.eq_ignore_ascii_case("-//W3C//DTD HTML 4//EN")
                    {
                        return true;
                    }
                }
            }
        }
        let Some(node) = self.node() else {
            return false;
        };
        let mut last_child = self.doc.last_child(node);
        while let Some(lc) = last_child {
            if self.doc.node(lc).node_type != NodeType::Comment {
                break;
            }
            last_child = self.doc.prev_sibling(lc);
        }
        match last_child {
            None => {
                if self.doc.node(node).node_type != NodeType::Element && self.doc.node(node).content.is_some() {
                    return false;
                }
                if ALLOW_PCDATA.contains(&name) {
                    return false;
                }
            }
            Some(lc) => {
                let lc = self.doc.node(lc);
                if lc.node_type == NodeType::Text {
                    return false;
                }
                if let Some(n) = lc.name.as_deref() {
                    if ALLOW_PCDATA.contains(&n) {
                        return false;
                    }
                }
            }
        }
        true
    }

    // ------------------------------------------------------------------
    // Names and attribute values
    // ------------------------------------------------------------------

    /// htmlSkipBogusComment
    fn skip_bogus_comment(&mut self) {
        // "Incorrectly opened comment"
        loop {
            let c = self.cur_b();
            if c == 0 {
                break;
            }
            self.next();
            if c == b'>' {
                break;
            }
        }
    }

    /// htmlParseHTMLName
    fn parse_html_name(&mut self) -> Option<String> {
        let c = self.cur_b();
        if !is_ascii_letter(c) && c != b'_' && c != b':' && c != b'.' {
            return None;
        }
        let mut loc = Vec::new();
        while loc.len() < BUFFER_SIZE {
            let c = self.cur_b();
            if !(is_ascii_letter(c) || is_ascii_digit(c) || c == b':' || c == b'-' || c == b'_' || c == b'.') {
                break;
            }
            loc.push(c.to_ascii_lowercase());
            self.next();
        }
        Some(bytes_to_string(&loc))
    }

    /// htmlParseHTMLName_nonInvasive
    fn parse_html_name_non_invasive(&self) -> Option<String> {
        let c = self.nxt(1);
        if !is_ascii_letter(c) && c != b'_' && c != b':' {
            return None;
        }
        let mut loc = Vec::new();
        while loc.len() < BUFFER_SIZE {
            let c = self.nxt(1 + loc.len());
            if !(is_ascii_letter(c) || is_ascii_digit(c) || c == b':' || c == b'-' || c == b'_') {
                break;
            }
            loc.push(c.to_ascii_lowercase());
        }
        Some(bytes_to_string(&loc))
    }

    /// htmlParseName
    fn parse_name(&mut self) -> Option<String> {
        let start = self.cur;
        let mut i = start;
        let at = |i: usize| self.input.get(i).copied().unwrap_or(0);
        let c = at(i);
        if c.is_ascii_alphabetic() || c == b'_' || c == b':' {
            i += 1;
            loop {
                let c = at(i);
                if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b':' || c == b'.' {
                    i += 1;
                } else {
                    break;
                }
            }
            if i >= self.input.len() {
                return None;
            }
            let c = at(i);
            if c > 0 && c < 0x80 {
                let ret = bytes_to_string(&self.input[start..i]);
                self.cur = i;
                return Some(ret);
            }
        }
        self.parse_name_complex()
    }

    /// htmlParseNameComplex
    fn parse_name_complex(&mut self) -> Option<String> {
        let (mut c, mut l) = self.current_char();
        if c == b' ' as u32
            || c == b'>' as u32
            || c == b'/' as u32
            || (!is_letter(c) && c != b'_' as u32 && c != b':' as u32)
        {
            return None;
        }
        let start = self.cur;
        while c != b' ' as u32
            && c != b'>' as u32
            && c != b'/' as u32
            && (is_letter(c)
                || is_digit(c)
                || c == b'.' as u32
                || c == b'-' as u32
                || c == b'_' as u32
                || c == b':' as u32
                || is_combining(c)
                || is_extender(c))
        {
            self.nextl(l);
            (c, l) = self.current_char();
        }
        Some(bytes_to_string(&self.input[start..self.cur]))
    }

    /// htmlParseHTMLAttribute
    fn parse_html_attribute(&mut self, stop: u8) -> Option<String> {
        let mut out: Vec<u8> = Vec::new();
        while self.cur_b() != 0 && self.cur_b() != stop {
            if stop == 0 && self.cur_b() == b'>' {
                break;
            }
            if stop == 0 && is_blank_ch(self.cur_b() as u32) {
                break;
            }
            if self.cur_b() == b'&' {
                if self.nxt(1) == b'#' {
                    let c = self.parse_char_ref();
                    push_utf8(&mut out, c);
                } else {
                    let (ent, name) = self.parse_entity_ref();
                    match name {
                        None => out.push(b'&'),
                        Some(name) => match ent {
                            None => {
                                out.push(b'&');
                                out.extend_from_slice(name.as_bytes());
                            }
                            Some(c) => push_utf8(&mut out, c),
                        },
                    }
                }
            } else {
                let (c, _l) = self.current_char();
                push_utf8(&mut out, c);
                self.next();
            }
        }
        // the buffer is a C string: a NUL from a character reference ends it
        if let Some(p) = out.iter().position(|&b| b == 0) {
            out.truncate(p);
        }
        Some(bytes_to_string(&out))
    }

    /// htmlParseEntityRef: (entity value, name)
    fn parse_entity_ref(&mut self) -> (Option<u32>, Option<String>) {
        let mut ent = None;
        let mut str = None;
        if self.cur_b() == b'&' {
            self.next();
            match self.parse_name() {
                None => {
                    // "htmlParseEntityRef: no name"
                    self.parse_err();
                }
                Some(name) => {
                    if self.cur_b() == b';' {
                        ent = entity_lookup(&name);
                        str = Some(name);
                        if ent.is_some() {
                            self.next();
                        }
                    } else {
                        // "htmlParseEntityRef: expecting ';'"
                        self.parse_err();
                        str = Some(name);
                    }
                }
            }
        }
        (ent, str)
    }

    /// htmlParseAttValue
    fn parse_att_value(&mut self) -> Option<String> {
        if self.cur_b() == b'"' {
            self.next();
            let ret = self.parse_html_attribute(b'"');
            if self.cur_b() != b'"' {
                self.parse_err();
            } else {
                self.next();
            }
            ret
        } else if self.cur_b() == b'\'' {
            self.next();
            let ret = self.parse_html_attribute(b'\'');
            if self.cur_b() != b'\'' {
                self.parse_err();
            } else {
                self.next();
            }
            ret
        } else {
            self.parse_html_attribute(0)
        }
    }

    /// htmlParseSystemLiteral
    fn parse_system_literal(&mut self) -> Option<String> {
        let quote = self.cur_b();
        if quote != b'"' && quote != b'\'' {
            self.parse_err();
            return None;
        }
        self.next();
        let start = self.cur;
        let mut err = false;
        while self.cur_b() != 0 && self.cur_b() != quote {
            if !is_char_ch(self.cur_b()) {
                err = true;
            }
            self.next();
        }
        if self.cur_b() != quote {
            self.parse_err();
            None
        } else {
            let ret = bytes_to_string(&self.input[start..self.cur]);
            self.next();
            if err { None } else { Some(ret) }
        }
    }

    /// htmlParsePubidLiteral
    fn parse_pubid_literal(&mut self) -> Option<String> {
        let quote = self.cur_b();
        if quote != b'"' && quote != b'\'' {
            self.parse_err();
            return None;
        }
        self.next();
        let start = self.cur;
        let mut err = false;
        while self.cur_b() != 0 && self.cur_b() != quote {
            if !is_pubid_char_ch(self.cur_b()) {
                err = true;
            }
            self.next();
        }
        if self.cur_b() != quote {
            self.parse_err();
            None
        } else {
            let ret = bytes_to_string(&self.input[start..self.cur]);
            self.next();
            if err { None } else { Some(ret) }
        }
    }

    // ------------------------------------------------------------------
    // Content
    // ------------------------------------------------------------------

    /// htmlParseScript
    fn parse_script(&mut self) {
        let mut buf: Vec<u8> = Vec::new();
        let (mut cur, mut l) = self.current_char();
        while cur != 0 {
            if cur == b'<' as u32 && self.nxt(1) == b'/' {
                if self.recovery {
                    let name = self.name().unwrap_or("").as_bytes().to_vec();
                    let tail = &self.input[(self.cur + 2).min(self.input.len())..];
                    let n = name.len().min(tail.len());
                    if tail.len() >= name.len() && tail[..n].eq_ignore_ascii_case(&name) {
                        break;
                    }
                    self.parse_err();
                } else if self.nxt(2).is_ascii_alphabetic() {
                    break;
                }
            }
            if is_char(cur) {
                Self::copy_buf(&mut buf, cur);
            } else {
                self.parse_err();
            }
            if buf.len() >= BIG_BUFFER_SIZE {
                self.sax_cdata_block(&buf);
                buf.clear();
            }
            self.nextl(l);
            (cur, l) = self.current_char();
        }
        if !buf.is_empty() && !self.disable_sax {
            self.sax_cdata_block(&buf);
        }
    }

    fn flush_char_data(&mut self, buf: &[u8]) {
        if self.disable_sax {
            return;
        }
        if self.are_blanks(buf) {
            if self.keep_blanks {
                self.sax_characters(buf);
            }
            // else: ignorableWhitespace (xmlSAX2IgnorableWhitespace does nothing)
        } else {
            self.check_paragraph();
            self.sax_characters(buf);
        }
    }

    /// htmlParseCharDataInternal / htmlParseCharData
    fn parse_char_data(&mut self) {
        let mut buf: Vec<u8> = Vec::new();
        let (mut cur, mut l) = self.current_char();
        while cur != b'<' as u32 && cur != b'&' as u32 && cur != 0 {
            if !is_char(cur) {
                self.parse_err();
            } else {
                Self::copy_buf(&mut buf, cur);
            }
            if buf.len() >= BIG_BUFFER_SIZE {
                self.flush_char_data(&buf);
                buf.clear();
            }
            self.nextl(l);
            (cur, l) = self.current_char();
        }
        if !buf.is_empty() {
            self.flush_char_data(&buf);
        } else if cur == 0 {
            self.eof = true;
        }
    }

    /// htmlParseExternalID: (URI, publicID)
    fn parse_external_id(&mut self) -> (Option<String>, Option<String>) {
        let mut uri = None;
        let mut public_id = None;
        if self.upp(0) == b'S'
            && self.upp(1) == b'Y'
            && self.upp(2) == b'S'
            && self.upp(3) == b'T'
            && self.upp(4) == b'E'
            && self.upp(5) == b'M'
        {
            self.skip(6);
            if !is_blank_ch(self.cur_b() as u32) {
                self.parse_err();
            }
            self.skip_blanks();
            uri = self.parse_system_literal();
            if uri.is_none() {
                self.parse_err();
            }
        } else if self.upp(0) == b'P'
            && self.upp(1) == b'U'
            && self.upp(2) == b'B'
            && self.upp(3) == b'L'
            && self.upp(4) == b'I'
            && self.upp(5) == b'C'
        {
            self.skip(6);
            if !is_blank_ch(self.cur_b() as u32) {
                self.parse_err();
            }
            self.skip_blanks();
            public_id = self.parse_pubid_literal();
            if public_id.is_none() {
                self.parse_err();
            }
            self.skip_blanks();
            if self.cur_b() == b'"' || self.cur_b() == b'\'' {
                uri = self.parse_system_literal();
            }
        }
        (uri, public_id)
    }

    /// htmlParsePI
    fn parse_pi(&mut self) {
        if self.cur_b() != b'<' || self.nxt(1) != b'?' {
            return;
        }
        self.skip(2);
        let Some(target) = self.parse_name() else {
            // "PI is not started correctly"
            self.parse_err();
            return;
        };
        if self.cur_b() == b'>' {
            self.skip(1);
            if !self.disable_sax {
                self.sax_processing_instruction(&target, None);
            }
            return;
        }
        let mut buf: Vec<u8> = Vec::new();
        if !is_blank_ch(self.cur_b() as u32) {
            self.parse_err();
        }
        self.skip_blanks();
        let (mut cur, mut l) = self.current_char();
        while cur != 0 && cur != b'>' as u32 {
            if is_char(cur) {
                Self::copy_buf(&mut buf, cur);
            } else {
                self.parse_err();
            }
            self.nextl(l);
            (cur, l) = self.current_char();
        }
        if cur != b'>' as u32 {
            // "ParsePI: PI %s never end ..."
            self.parse_err();
        } else {
            self.skip(1);
            if !self.disable_sax {
                self.sax_processing_instruction(&target, Some(&buf));
            }
        }
    }

    /// htmlParseComment
    fn parse_comment(&mut self) {
        if self.cur_b() != b'<' || self.nxt(1) != b'!' || self.nxt(2) != b'-' || self.nxt(3) != b'-' {
            return;
        }
        self.skip(4);
        let mut buf: Vec<u8> = Vec::new();
        let (mut q, ql) = self.current_char();
        let mut cur: u32;
        'finished: {
            if q == 0 {
                return self.comment_unfinished();
            }
            if q == b'>' as u32 {
                // "Comment abruptly ended"
                self.parse_err();
                cur = b'>' as u32;
                break 'finished;
            }
            self.nextl(ql);
            let (mut r, rl) = self.current_char();
            if r == 0 {
                return self.comment_unfinished();
            }
            if q == b'-' as u32 && r == b'>' as u32 {
                self.parse_err();
                cur = b'>' as u32;
                break 'finished;
            }
            self.nextl(rl);
            let mut l;
            (cur, l) = self.current_char();
            while cur != 0 && (cur != b'>' as u32 || r != b'-' as u32 || q != b'-' as u32) {
                self.nextl(l);
                let (next, nl) = self.current_char();
                if q == b'-' as u32 && r == b'-' as u32 && cur == b'!' as u32 && next == b'>' as u32 {
                    // "Comment incorrectly closed by '--!>'"
                    self.parse_err();
                    cur = b'>' as u32;
                    break;
                }
                if is_char(q) {
                    Self::copy_buf(&mut buf, q);
                } else {
                    self.parse_err();
                }
                q = r;
                r = cur;
                cur = next;
                l = nl;
            }
        }
        if cur == b'>' as u32 {
            self.next();
            if !self.disable_sax {
                self.sax_comment(&buf);
            }
            return;
        }
        self.comment_unfinished();
    }

    fn comment_unfinished(&mut self) {
        // "Comment not terminated"
        self.parse_err();
    }

    /// htmlParseCharRef
    fn parse_char_ref(&mut self) -> u32 {
        let mut val: u32 = 0;
        if self.cur_b() == b'&' && self.nxt(1) == b'#' && (self.nxt(2) == b'x' || self.nxt(2) == b'X') {
            self.skip(3);
            while self.cur_b() != b';' {
                let c = self.cur_b();
                let d = match c {
                    b'0'..=b'9' => (c - b'0') as u32,
                    b'a'..=b'f' => (c - b'a') as u32 + 10,
                    b'A'..=b'F' => (c - b'A') as u32 + 10,
                    _ => {
                        // "htmlParseCharRef: missing semicolon"
                        self.parse_err();
                        break;
                    }
                };
                if val < 0x110000 {
                    val = val * 16 + d;
                }
                self.next();
            }
            if self.cur_b() == b';' {
                self.next();
            }
        } else if self.cur_b() == b'&' && self.nxt(1) == b'#' {
            self.skip(2);
            while self.cur_b() != b';' {
                let c = self.cur_b();
                if c.is_ascii_digit() {
                    if val < 0x110000 {
                        val = val * 10 + (c - b'0') as u32;
                    }
                } else {
                    self.parse_err();
                    break;
                }
                self.next();
            }
            if self.cur_b() == b';' {
                self.next();
            }
        } else {
            self.parse_err();
        }
        if is_char(val) {
            return val;
        }
        self.parse_err();
        0
    }

    /// htmlParseDocTypeDecl
    fn parse_doctype_decl(&mut self) {
        self.skip(9);
        self.skip_blanks();
        let name = self.parse_name();
        if name.is_none() {
            self.parse_err();
        }
        self.skip_blanks();
        let (uri, external_id) = self.parse_external_id();
        self.skip_blanks();
        if self.cur_b() != b'>' {
            // "DOCTYPE improperly terminated"
            self.parse_err();
            while self.cur_b() != 0 && self.cur_b() != b'>' {
                self.next();
            }
        }
        if self.cur_b() == b'>' {
            self.next();
        }
        if !self.disable_sax {
            self.sax_internal_subset(name, external_id, uri);
        }
    }

    /// htmlParseAttribute
    fn parse_attribute(&mut self) -> (Option<String>, Option<String>) {
        let Some(name) = self.parse_html_name() else {
            // "error parsing attribute name"
            self.parse_err();
            return (None, None);
        };
        let mut val = None;
        self.skip_blanks();
        if self.cur_b() == b'=' {
            self.next();
            self.skip_blanks();
            val = self.parse_att_value();
        }
        (Some(name), val)
    }

    /// htmlCheckEncodingDirect
    fn check_encoding_direct(&mut self, encoding: &str) {
        if self.input_encoding.is_some() {
            return;
        }
        let encoding = encoding.trim_start_matches([' ', '\t']);
        self.input_encoding = Some(encoding.to_string());
        // The wrapper of DOMLex declares utf-8 before any content: decode as UTF-8.
        self.charset_utf8 = true;
    }

    /// htmlCheckEncoding
    fn check_encoding(&mut self, attvalue: &str) {
        let lower = attvalue.to_ascii_lowercase();
        let mut pos = lower.find("charset").map(|p| p + 7);
        if let Some(p) = pos {
            if is_blank_ch(attvalue.as_bytes().get(p).copied().unwrap_or(0) as u32) {
                pos = attvalue.find('=');
            }
        }
        if let Some(p) = pos {
            if attvalue.as_bytes().get(p) == Some(&b'=') {
                let enc = attvalue[p + 1..].to_string();
                self.check_encoding_direct(&enc);
            }
        }
    }

    /// htmlCheckMeta
    fn check_meta(&mut self, atts: &[(String, Option<String>)]) {
        let mut http = false;
        let mut content: Option<String> = None;
        for (att, value) in atts {
            let Some(value) = value else {
                continue;
            };
            if att.eq_ignore_ascii_case("http-equiv") && value.eq_ignore_ascii_case("Content-Type") {
                http = true;
            } else if att.eq_ignore_ascii_case("charset") {
                let v = value.clone();
                self.check_encoding_direct(&v);
            } else if att.eq_ignore_ascii_case("content") {
                content = Some(value.clone());
            }
        }
        if http {
            if let Some(content) = content {
                self.check_encoding(&content);
            }
        }
    }

    /// htmlParseStartTag: -1 error, 0 success, 1 discarded
    fn parse_start_tag(&mut self) -> i32 {
        if self.eof {
            return -1;
        }
        if self.cur_b() != b'<' {
            return -1;
        }
        self.next();
        let Some(name) = self.parse_html_name() else {
            // "htmlParseStartTag: invalid element name"
            self.parse_err();
            while self.cur_b() != 0 && self.cur_b() != b'>' && !self.eof {
                self.next();
            }
            return -1;
        };
        let meta = name == "meta";
        self.auto_close(Some(&name));
        self.check_implied(&name);
        let mut discardtag = 0;
        if !self.name_tab.is_empty() && name == "html" {
            self.parse_err();
            discardtag = 1;
            self.depth += 1;
        }
        if self.name_tab.len() != 1 && name == "head" {
            self.parse_err();
            discardtag = 1;
            self.depth += 1;
        }
        if name == "body" {
            let count = self.name_tab.iter().filter(|n| *n == "body").count();
            for _ in 0..count {
                self.parse_err();
                discardtag = 1;
                self.depth += 1;
            }
        }
        let mut atts: Vec<(String, Option<String>)> = Vec::new();
        self.skip_blanks();
        while self.cur_b() != 0 && self.cur_b() != b'>' && (self.cur_b() != b'/' || self.nxt(1) != b'>') {
            let (attname, attvalue) = self.parse_attribute();
            if let Some(attname) = attname {
                if atts.iter().any(|(n, _)| *n == attname) {
                    // "Attribute %s redefined"
                    self.parse_err();
                } else {
                    atts.push((attname, attvalue));
                }
            } else {
                while self.cur_b() != 0
                    && !is_blank_ch(self.cur_b() as u32)
                    && self.cur_b() != b'>'
                    && (self.cur_b() != b'/' || self.nxt(1) != b'>')
                {
                    self.next();
                }
            }
            self.skip_blanks();
        }
        if meta && !atts.is_empty() {
            self.check_meta(&atts);
        }
        if discardtag == 0 {
            self.name_push(&name);
            if atts.is_empty() {
                self.sax_start_element(&name, None);
            } else {
                self.sax_start_element(&name, Some(&atts));
            }
        }
        discardtag
    }

    /// htmlParseEndTag
    fn parse_end_tag(&mut self) -> bool {
        if self.cur_b() != b'<' || self.nxt(1) != b'/' {
            self.parse_err();
            return false;
        }
        self.skip(2);
        let Some(name) = self.parse_html_name() else {
            return false;
        };
        self.skip_blanks();
        if self.cur_b() != b'>' {
            // "End tag : expected '>'"
            self.parse_err();
            while self.cur_b() != 0 && self.cur_b() != b'>' {
                self.next();
            }
        }
        if self.cur_b() == b'>' {
            self.next();
        }
        if self.depth > 0 && (name == "html" || name == "body" || name == "head") {
            self.depth -= 1;
            return false;
        }
        if !self.name_tab.iter().any(|n| *n == name) {
            // "Unexpected end tag : %s"
            self.parse_err();
            return false;
        }
        self.auto_close_on_close(&name);
        if self.name().is_some() && self.name() != Some(name.as_str()) {
            self.parse_err();
        }
        if self.name() == Some(name.as_str()) {
            self.sax_end_element();
            self.name_pop();
            true
        } else {
            false
        }
    }

    /// htmlParseReference
    fn parse_reference(&mut self) {
        if self.cur_b() != b'&' {
            return;
        }
        if self.nxt(1) == b'#' {
            let c = self.parse_char_ref();
            if c == 0 {
                return;
            }
            let mut out = Vec::new();
            push_utf8(&mut out, c);
            self.check_paragraph();
            self.sax_characters(&out);
        } else {
            let (ent, name) = self.parse_entity_ref();
            let Some(name) = name else {
                self.check_paragraph();
                self.sax_characters(b"&");
                return;
            };
            match ent {
                Some(c) if c > 0 => {
                    let mut out = Vec::new();
                    push_utf8(&mut out, c);
                    self.check_paragraph();
                    self.sax_characters(&out);
                }
                _ => {
                    self.check_paragraph();
                    self.sax_characters(b"&");
                    self.sax_characters(name.as_bytes());
                }
            }
        }
    }

    /// htmlParserFinishElementParsing
    fn finish_element_parsing(&mut self) {
        if self.cur_b() == 0 {
            self.auto_close_on_end();
        }
    }

    /// htmlParseElementInternal
    fn parse_element_internal(&mut self) {
        if self.eof {
            return;
        }
        let failed = self.parse_start_tag();
        let name = self.name_owned();
        let Some(name) = name.filter(|_| failed != -1) else {
            if self.cur_b() == b'>' {
                self.next();
            }
            return;
        };
        let empty = tag_lookup_empty(&name);
        if empty.is_none() {
            // "Tag %s invalid"
            self.parse_err();
        }
        if self.cur_b() == b'/' && self.nxt(1) == b'>' {
            self.skip(2);
            self.sax_end_element();
            self.name_pop();
            return;
        }
        if self.cur_b() == b'>' {
            self.next();
        } else {
            // "Couldn't find end of Start Tag %s"
            self.parse_err();
            if self.name() == Some(name.as_str()) {
                self.node_pop();
                self.name_pop();
            }
            self.finish_element_parsing();
            return;
        }
        if empty == Some(true) {
            self.sax_end_element();
            self.name_pop();
        }
    }

    /// htmlParseContentInternal
    fn parse_content_internal(&mut self) {
        let mut current_node = self.name_owned();
        let mut depth = self.name_tab.len();
        loop {
            if self.eof {
                break;
            }
            if self.cur_b() == b'<' && self.nxt(1) == b'/' {
                if self.parse_end_tag() && (current_node.is_some() || self.name_tab.is_empty()) {
                    current_node = self.name_owned();
                    depth = self.name_tab.len();
                }
                continue;
            } else if self.cur_b() == b'<'
                && (is_ascii_letter(self.nxt(1)) || self.nxt(1) == b'_' || self.nxt(1) == b':')
            {
                match self.parse_html_name_non_invasive() {
                    None => {
                        self.parse_err();
                        self.finish_element_parsing();
                        current_node = self.name_owned();
                        depth = self.name_tab.len();
                        continue;
                    }
                    Some(name) => {
                        if let Some(cur_name) = self.name() {
                            if check_auto_close(&name, cur_name) {
                                self.auto_close(Some(&name));
                                continue;
                            }
                        }
                    }
                }
            }
            if !self.name_tab.is_empty()
                && depth >= self.name_tab.len()
                && !str_eq(current_node.as_deref(), self.name())
            {
                self.finish_element_parsing();
                current_node = self.name_owned();
                depth = self.name_tab.len();
                continue;
            }
            if self.cur_b() != 0 && matches!(current_node.as_deref(), Some("script") | Some("style")) {
                self.parse_script();
            } else if self.cur_b() == b'<' && self.nxt(1) == b'!' {
                if self.upp(2) == b'D'
                    && self.upp(3) == b'O'
                    && self.upp(4) == b'C'
                    && self.upp(5) == b'T'
                    && self.upp(6) == b'Y'
                    && self.upp(7) == b'P'
                    && self.upp(8) == b'E'
                {
                    // "Misplaced DOCTYPE declaration"
                    self.parse_err();
                    self.parse_doctype_decl();
                } else if self.nxt(2) == b'-' && self.nxt(3) == b'-' {
                    self.parse_comment();
                } else {
                    self.skip_bogus_comment();
                }
            } else if self.cur_b() == b'<' && self.nxt(1) == b'?' {
                self.parse_pi();
            } else if self.cur_b() == b'<' && is_ascii_letter(self.nxt(1)) {
                self.parse_element_internal();
                current_node = self.name_owned();
                depth = self.name_tab.len();
            } else if self.cur_b() == b'<' {
                if !self.disable_sax {
                    self.sax_characters(b"<");
                }
                self.next();
            } else if self.cur_b() == b'&' {
                self.parse_reference();
            } else if self.cur_b() == 0 {
                self.auto_close_on_end();
                break;
            } else {
                self.parse_char_data();
            }
        }
    }

    fn at_comment_or_pi(&self) -> bool {
        (self.cur_b() == b'<' && self.nxt(1) == b'!' && self.nxt(2) == b'-' && self.nxt(3) == b'-')
            || (self.cur_b() == b'<' && self.nxt(1) == b'?')
    }

    /// htmlParseDocument
    pub(crate) fn parse_document(&mut self) -> bool {
        self.html = 1;
        self.skip_blanks();
        if self.cur_b() == 0 {
            // "Document is empty"
            self.parse_err();
        }
        // startDocument: the document exists from the start
        while self.at_comment_or_pi() {
            self.parse_comment();
            self.parse_pi();
            self.skip_blanks();
        }
        if self.cur_b() == b'<'
            && self.nxt(1) == b'!'
            && self.upp(2) == b'D'
            && self.upp(3) == b'O'
            && self.upp(4) == b'C'
            && self.upp(5) == b'T'
            && self.upp(6) == b'Y'
            && self.upp(7) == b'P'
            && self.upp(8) == b'E'
        {
            self.parse_doctype_decl();
        }
        self.skip_blanks();
        while self.at_comment_or_pi() {
            self.parse_comment();
            self.parse_pi();
            self.skip_blanks();
        }
        self.parse_content_internal();
        if self.cur_b() == 0 {
            self.auto_close_on_end();
        }
        if self.doc.get_int_subset().is_none() {
            self.doc.create_int_subset(
                Some("html".to_string()),
                Some("-//W3C//DTD HTML 4.0 Transitional//EN".to_string()),
                Some("http://www.w3.org/TR/REC-html40/loose.dtd".to_string()),
            );
        }
        self.well_formed
    }
}

/// DOMDocument::loadHTML($html, $options): the parsed document.
pub(crate) fn load_html(html: &str, options: u32) -> Document {
    let mut ctxt = HtmlParserCtxt::new(html.as_bytes(), options);
    ctxt.parse_document();
    ctxt.doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted_for_bsearch() {
        assert!(HTML_START_CLOSE.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1)));
        assert!(HTML40_ELEMENT_TABLE.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn split_qname() {
        assert_eq!(split_qname_local("foo:bar"), "bar");
        assert_eq!(split_qname_local("a:b:c"), "b:c");
        assert_eq!(split_qname_local("p:"), "p:");
        assert_eq!(split_qname_local(":x"), ":x");
    }
}
