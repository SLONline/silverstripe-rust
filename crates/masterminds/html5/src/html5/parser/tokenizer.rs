//! `Masterminds\HTML5\Parser\Tokenizer`: reads the Scanner and emits EventHandler events.
//! Ported 1:1 (including its quirks and parse error messages), because SilverStripe's HTMLValue
//! parses content with it and the frontend output must stay byte-identical.

use super::character_reference;
use super::event_handler::{DOCTYPE_NONE, DOCTYPE_PUBLIC, DOCTYPE_SYSTEM, EventHandler};
use super::scanner::Scanner;
use super::utf8_utils;
use crate::html5::elements::{self as el, TEXT_RAW, TEXT_RCDATA};

/// `Tokenizer::CONFORMANT_XML`.
pub const CONFORMANT_XML: &str = "xml";
/// `Tokenizer::CONFORMANT_HTML`.
pub const CONFORMANT_HTML: &str = "html";

/// `Masterminds\HTML5\Parser\Tokenizer`.
pub struct Tokenizer<'a, H: EventHandler> {
    scanner: Scanner,
    events: &'a mut H,
    text: Vec<u8>,
    carry_on: bool,
    text_mode: u32,
    until_tag: Option<String>,
    /// CONFORMANT_XML keeps the case of tag names
    xml: bool,
}

fn s(v: &[u8]) -> String {
    String::from_utf8_lossy(v).into_owned()
}

/// A token for an error message: PHP prints false as ''
fn t(tok: Option<u8>) -> String {
    tok.map(|c| s(&[c])).unwrap_or_default()
}

fn is_alpha(c: Option<u8>) -> bool {
    matches!(c, Some(c) if c.is_ascii_alphabetic())
}

impl<'a, H: EventHandler> Tokenizer<'a, H> {
    /// Tokenizer::__construct($scanner, $eventHandler, $mode)
    pub fn new(scanner: Scanner, event_handler: &'a mut H, mode: &str) -> Self {
        Tokenizer {
            scanner,
            events: event_handler,
            text: vec![],
            carry_on: true,
            text_mode: 0,
            until_tag: None,
            xml: mode == CONFORMANT_XML,
        }
    }

    /// Tokenizer::parse(): runs until EOF
    pub fn parse(&mut self) {
        loop {
            self.consume_data();
            if !self.carry_on {
                break;
            }
        }
    }

    /// Tokenizer::setTextMode()
    pub fn set_text_mode(&mut self, textmode: u32, until_tag: Option<String>) {
        self.text_mode = textmode & (TEXT_RAW | TEXT_RCDATA);
        self.until_tag = until_tag;
    }

    fn consume_data(&mut self) -> bool {
        let mut tok = self.scanner.current();
        if tok == Some(b'&') {
            let r = self.decode_character_reference(false);
            self.buffer(r.as_bytes());
            tok = self.scanner.current();
        }
        if tok == Some(b'<') {
            self.flush_buffer();
            tok = self.scanner.next();
            match tok {
                None => self.parse_error("Illegal tag opening"),
                Some(b'!') => {
                    self.markup_declaration();
                }
                Some(b'/') => {
                    self.end_tag();
                }
                Some(b'?') => {
                    self.processing_instruction();
                }
                t if is_alpha(t) => {
                    self.tag_name();
                }
                _ => {
                    self.parse_error("Illegal tag opening");
                    self.character_data();
                }
            }
            tok = self.scanner.current();
        }
        match tok {
            None => self.eof(),
            Some(t) => match self.text_mode {
                TEXT_RAW => {
                    self.raw_text(t);
                }
                TEXT_RCDATA => {
                    self.rcdata(t);
                }
                _ => {
                    if t == b'<' || t == b'&' {
                    } else if t == 0 {
                        self.parse_error("Received null character.");
                        self.text.push(0);
                        self.scanner.consume(1);
                    } else if let Some(v) = self.scanner.chars_until(b"<&\0") {
                        self.text.extend_from_slice(&v);
                    }
                }
            },
        }
        self.carry_on
    }

    fn character_data(&mut self) -> bool {
        let Some(tok) = self.scanner.current() else { return false };
        match self.text_mode {
            TEXT_RAW => self.raw_text(tok),
            TEXT_RCDATA => self.rcdata(tok),
            _ => {
                if tok == b'<' || tok == b'&' {
                    return false;
                }
                self.text_tok(tok)
            }
        }
    }

    /// Tokenizer::text()
    fn text_tok(&mut self, tok: u8) -> bool {
        if tok == 0 {
            self.parse_error("Received null character.");
        }
        self.buffer(&[tok]);
        self.scanner.consume(1);
        true
    }

    fn raw_text(&mut self, tok: u8) -> bool {
        let Some(until) = self.until_tag.clone() else { return self.text_tok(tok) };
        let sequence = format!("</{until}>");
        let txt = self.read_until_sequence(sequence.as_bytes());
        self.events.text(&s(&txt));
        self.set_text_mode(0, None);
        self.end_tag()
    }

    fn rcdata(&mut self, tok: u8) -> bool {
        let Some(until) = self.until_tag.clone() else { return self.text_tok(tok) };
        let sequence = format!("</{until}");
        let mut txt = vec![];
        let case_sensitive = !el::is_html5_element(&until);
        let mut tok = Some(tok);
        while let Some(t) = tok {
            if t == b'<' && self.scanner.sequence_matches(sequence.as_bytes(), case_sensitive) {
                break;
            }
            if t == b'&' {
                let r = self.decode_character_reference(false);
                txt.extend_from_slice(r.as_bytes());
                tok = self.scanner.current();
            } else {
                txt.push(t);
                tok = self.scanner.next();
            }
        }
        let mut len = sequence.len();
        self.scanner.consume(len);
        len += self.scanner.whitespace().unwrap_or(0);
        if self.scanner.current() != Some(b'>') {
            self.parse_error("Unclosed RCDATA end tag");
        }
        self.scanner.unconsume(len);
        self.events.text(&s(&txt));
        self.set_text_mode(0, None);
        self.end_tag()
    }

    fn eof(&mut self) {
        self.flush_buffer();
        self.events.eof();
        self.carry_on = false;
    }

    fn markup_declaration(&mut self) -> bool {
        let tok = self.scanner.next();
        if tok == Some(b'-') && self.scanner.peek() == Some(b'-') {
            self.scanner.consume(2);
            return self.comment();
        } else if tok == Some(b'D') || tok == Some(b'd') {
            return self.doctype();
        } else if tok == Some(b'[') {
            return self.cdata_section();
        }
        self.parse_error(&format!("Expected <!--, <![CDATA[, or <!DOCTYPE. Got <!{}", t(tok)));
        self.bogus_comment(b"<!");
        true
    }

    fn end_tag(&mut self) -> bool {
        if self.scanner.current() != Some(b'/') {
            return false;
        }
        let tok = self.scanner.next();
        if !is_alpha(tok) {
            self.parse_error(&format!("Expected tag name, got '{}'", t(tok)));
            if tok == Some(0) || tok.is_none() {
                return false;
            }
            return self.bogus_comment(b"</");
        }
        let mut name = self.scanner.chars_until(b"\n\x0C \t>").unwrap_or_default();
        if !self.xml {
            name.make_ascii_lowercase();
        }
        self.scanner.whitespace();
        let tok = self.scanner.current();
        if tok != Some(b'>') {
            self.parse_error(&format!("Expected >, got '{}'", t(tok)));
            self.scanner.chars_until(b">");
        }
        self.events.end_tag(&s(&name));
        self.scanner.consume(1);
        true
    }

    fn tag_name(&mut self) -> bool {
        let mut name = self
            .scanner
            .chars_while(b":_-0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz")
            .unwrap_or_default();
        if !self.xml {
            name.make_ascii_lowercase();
        }
        let name = s(&name);
        let mut attributes: Vec<(String, Option<String>)> = vec![];
        let mut self_close = false;
        loop {
            self.scanner.whitespace();
            if self.attribute(&mut attributes).is_err() {
                // ParseError: start tag inside of the attribute list
                self_close = false;
                break;
            }
            if self.is_tag_end(&mut self_close) {
                break;
            }
        }
        let mode = self.events.start_tag(&name, attributes, self_close);
        self.set_text_mode(mode, Some(name));
        self.scanner.consume(1);
        true
    }

    fn is_tag_end(&mut self, self_close: &mut bool) -> bool {
        let tok = self.scanner.current();
        if tok == Some(b'/') {
            self.scanner.consume(1);
            self.scanner.whitespace();
            let tok = self.scanner.current();
            if tok == Some(b'>') {
                *self_close = true;
                return true;
            }
            if tok.is_none() {
                self.parse_error("Unexpected EOF inside of tag.");
                return true;
            }
            self.parse_error(&format!("Unexpected '{}' inside of a tag.", t(tok)));
            return false;
        }
        if tok == Some(b'>') {
            return true;
        }
        if tok.is_none() {
            self.parse_error("Unexpected EOF inside of tag.");
            return true;
        }
        false
    }

    /// Err = ParseError('Start tag inside of attribute.')
    fn attribute(&mut self, attributes: &mut Vec<(String, Option<String>)>) -> Result<bool, super::parse_error::ParseError> {
        let tok = self.scanner.current();
        if matches!(tok, Some(b'/') | Some(b'>') | None) {
            return Ok(false);
        }
        if tok == Some(b'<') {
            self.parse_error("Unexpected '<' inside of attributes list.");
            self.scanner.unconsume(1);
            return Err(super::parse_error::ParseError("Start tag inside of attribute.".into()));
        }
        let mut name = self.scanner.chars_until(b"/>=\n\x0C\t ").unwrap_or_default().to_ascii_lowercase();
        if name.is_empty() {
            let tok = self.scanner.current();
            self.parse_error(&format!("Expected an attribute name, got {}.", t(tok)));
            name = tok.map(|c| vec![c]).unwrap_or_default();
            self.scanner.consume(1);
        }
        let mut is_valid_attribute = true;
        let invalid_char = name.iter().any(|&c| {
            (0x01..=0x2C).contains(&c) || c == b'/' || (0x3B..=0x40).contains(&c) || (0x5B..=0x5E).contains(&c) || c == 0x60 || (0x7B..=0x7F).contains(&c)
        });
        if invalid_char {
            self.parse_error(&format!("Unexpected characters in attribute name: {}", s(&name)));
            is_valid_attribute = false;
        } else if matches!(name.first(), Some(b'0'..=b'9' | b'.' | b'-')) {
            self.parse_error(&format!("Unexpected character at the begining of attribute name: {}", s(&name)));
            is_valid_attribute = false;
        }
        self.scanner.whitespace();
        let val = self.attribute_value();
        let name = s(&name);
        if is_valid_attribute && !attributes.iter().any(|(k, _)| *k == name) {
            attributes.push((name, val.map(|v| s(&v))));
        }
        Ok(true)
    }

    fn attribute_value(&mut self) -> Option<Vec<u8>> {
        if self.scanner.current() != Some(b'=') {
            return None;
        }
        self.scanner.consume(1);
        self.scanner.whitespace();
        let tok = self.scanner.current();
        match tok {
            Some(b'\n' | 0x0C | b' ' | b'\t') => None,
            Some(q @ (b'"' | b'\'')) => {
                self.scanner.consume(1);
                Some(self.quoted_attribute_value(q))
            }
            Some(b'>') => {
                self.parse_error("Expected attribute value, got tag end.");
                None
            }
            Some(b'=' | b'`') => {
                self.parse_error(&format!("Expecting quotes, got {}.", t(tok)));
                Some(self.unquoted_attribute_value())
            }
            _ => Some(self.unquoted_attribute_value()),
        }
    }

    fn quoted_attribute_value(&mut self, quote: u8) -> Vec<u8> {
        let mut val = vec![];
        loop {
            match self.scanner.chars_until(&[quote, b'&']) {
                Some(tokens) => val.extend_from_slice(&tokens),
                None => break,
            }
            if self.scanner.current() == Some(b'&') {
                let r = self.decode_character_reference(true);
                val.extend_from_slice(r.as_bytes());
                continue;
            }
            break;
        }
        self.scanner.consume(1);
        val
    }

    fn unquoted_attribute_value(&mut self) -> Vec<u8> {
        let mut val = vec![];
        let mut tok = self.scanner.current();
        while let Some(c) = tok {
            match c {
                b'\n' | 0x0C | b' ' | b'\t' | b'>' => break,
                b'&' => {
                    let r = self.decode_character_reference(true);
                    val.extend_from_slice(r.as_bytes());
                    tok = self.scanner.current();
                }
                b'\'' | b'"' | b'<' | b'=' | b'`' => {
                    self.parse_error(&format!("Unexpected chars in unquoted attribute value {}", t(tok)));
                    val.push(c);
                    tok = self.scanner.next();
                }
                _ => {
                    if let Some(v) = self.scanner.chars_until(b"\t\n\x0C >&\"'<=`") {
                        val.extend_from_slice(&v);
                    }
                    tok = self.scanner.current();
                }
            }
        }
        val
    }

    fn bogus_comment(&mut self, leading: &[u8]) -> bool {
        let mut comment = leading.to_vec();
        if let Some(tokens) = self.scanner.chars_until(b">") {
            comment.extend_from_slice(&tokens);
        }
        if let Some(tok) = self.scanner.current() {
            comment.push(tok);
        }
        self.flush_buffer();
        self.events.comment(&s(&comment));
        self.scanner.consume(1);
        true
    }

    fn comment(&mut self) -> bool {
        let mut tok = self.scanner.current().map(|c| vec![c]);
        let mut comment = vec![];
        if tok.as_deref() == Some(b">") {
            self.parse_error("Expected comment data, got '>'");
            self.events.comment("");
            self.scanner.consume(1);
            return true;
        }
        if tok.as_deref() == Some(b"\0") {
            tok = Some(utf8_utils::FFFD.as_bytes().to_vec());
        }
        while !self.is_comment_end() {
            if let Some(t) = &tok {
                comment.extend_from_slice(t);
            }
            tok = self.scanner.next().map(|c| vec![c]);
        }
        self.events.comment(&s(&comment));
        self.scanner.consume(1);
        true
    }

    fn is_comment_end(&mut self) -> bool {
        let tok = self.scanner.current();
        if tok.is_none() {
            self.parse_error("Unexpected EOF in a comment.");
            return true;
        }
        if tok != Some(b'-') || self.scanner.peek() != Some(b'-') {
            return false;
        }
        self.scanner.consume(2);
        if self.scanner.current() == Some(b'>') {
            return true;
        }
        if self.scanner.current() == Some(b'!') && self.scanner.peek() == Some(b'>') {
            self.scanner.consume(1);
            return true;
        }
        self.scanner.unconsume(2);
        false
    }

    fn doctype(&mut self) -> bool {
        if self.scanner.sequence_matches(b"DOCTYPE", false) {
            self.scanner.consume(7);
        } else {
            let chars = self.scanner.chars_while(b"DOCTYPEdoctype").unwrap_or_default();
            self.parse_error(&format!("Expected DOCTYPE, got {}", s(&chars)));
            let mut lead = b"<!".to_vec();
            lead.extend_from_slice(&chars);
            return self.bogus_comment(&lead);
        }
        self.scanner.whitespace();
        let tok = self.scanner.current();
        if tok.is_none() {
            self.events.doctype("html5", DOCTYPE_NONE, Some(""), true);
            self.eof();
            return true;
        }
        if tok == Some(0) {
            self.parse_error("Unexpected null character in DOCTYPE.");
        }
        let raw = self.scanner.chars_until(b" \n\x0C>").unwrap_or_default();
        let mut doctype_name = Vec::with_capacity(raw.len());
        for b in raw {
            if b == 0 {
                doctype_name.extend_from_slice(utf8_utils::FFFD.as_bytes());
            } else {
                doctype_name.push(b.to_ascii_lowercase());
            }
        }
        let doctype_name = s(&doctype_name);
        let tok = self.scanner.current();
        if tok.is_none() {
            self.parse_error("Unexpected EOF in DOCTYPE declaration.");
            self.events.doctype(&doctype_name, DOCTYPE_NONE, None, true);
            return true;
        }
        if tok == Some(b'>') {
            if doctype_name.is_empty() {
                self.parse_error("Expected a DOCTYPE name. Got nothing.");
                self.events.doctype(&doctype_name, 0, None, true);
                self.scanner.consume(1);
                return true;
            }
            self.events.doctype(&doctype_name, 0, None, false);
            self.scanner.consume(1);
            return true;
        }
        self.scanner.whitespace();
        let pub_ = s(&self.scanner.get_ascii_alpha().unwrap_or_default()).to_ascii_uppercase();
        let white = self.scanner.whitespace().unwrap_or(0);
        if (pub_ == "PUBLIC" || pub_ == "SYSTEM") && white > 0 {
            let typ = if pub_ == "PUBLIC" { DOCTYPE_PUBLIC } else { DOCTYPE_SYSTEM };
            let Some(id) = self.quoted_string(b"\0>") else {
                self.events.doctype(&doctype_name, typ, Some(&pub_), false);
                return true;
            };
            if self.scanner.current().is_none() {
                self.parse_error("Unexpected EOF in DOCTYPE");
                self.events.doctype(&doctype_name, typ, Some(&id), true);
                return true;
            }
            self.scanner.whitespace();
            if self.scanner.current() == Some(b'>') {
                self.events.doctype(&doctype_name, typ, Some(&id), false);
                self.scanner.consume(1);
                return true;
            }
            self.scanner.chars_until(b">");
            self.parse_error("Malformed DOCTYPE.");
            self.events.doctype(&doctype_name, typ, Some(&id), true);
            self.scanner.consume(1);
            return true;
        }
        self.scanner.chars_until(b">");
        self.parse_error(&format!("Expected PUBLIC or SYSTEM. Got {pub_}."));
        self.events.doctype(&doctype_name, 0, None, true);
        self.scanner.consume(1);
        true
    }

    /// None = PHP false (no opening quote)
    fn quoted_string(&mut self, stopchars: &[u8]) -> Option<String> {
        let tok = self.scanner.current();
        if let Some(q @ (b'"' | b'\'')) = tok {
            self.scanner.consume(1);
            let mut mask = vec![q];
            mask.extend_from_slice(stopchars);
            let ret = self.scanner.chars_until(&mask);
            if self.scanner.current() == Some(q) {
                self.scanner.consume(1);
            } else {
                let cur = self.scanner.current();
                self.parse_error(&format!("Expected {}, got {}", t(tok), t(cur)));
            }
            return Some(ret.map(|r| s(&r)).unwrap_or_default());
        }
        None
    }

    fn cdata_section(&mut self) -> bool {
        let mut cdata = vec![];
        self.scanner.consume(1);
        let chars = self.scanner.chars_while(b"CDAT");
        if chars.as_deref() != Some(b"CDATA") || self.scanner.current() != Some(b'[') {
            let chars = chars.unwrap_or_default();
            self.parse_error(&format!("Expected [CDATA[, got {}", s(&chars)));
            let mut lead = b"<![".to_vec();
            lead.extend_from_slice(&chars);
            return self.bogus_comment(&lead);
        }
        let mut tok = self.scanner.next();
        loop {
            let Some(c) = tok else {
                self.parse_error("Unexpected EOF inside CDATA.");
                let mut lead = b"<![CDATA[".to_vec();
                lead.extend_from_slice(&cdata);
                self.bogus_comment(&lead);
                return true;
            };
            cdata.push(c);
            tok = self.scanner.next();
            if self.scanner.sequence_matches(b"]]>", true) {
                break;
            }
        }
        self.scanner.consume(3);
        self.events.cdata(&s(&cdata));
        true
    }

    fn processing_instruction(&mut self) -> bool {
        if self.scanner.current() != Some(b'?') {
            return false;
        }
        let tok = self.scanner.next();
        let proc_name = self.scanner.get_ascii_alpha().unwrap_or_default();
        let white = self.scanner.whitespace().unwrap_or(0);
        // PHP: `false == current()` is also true for "0"
        if proc_name.is_empty() || white == 0 || matches!(self.scanner.current(), None | Some(b'0')) {
            self.parse_error(&format!("Expected processing instruction name, got {}", t(tok)));
            let mut lead = b"<?".to_vec();
            if let Some(c) = tok {
                lead.push(c);
            }
            lead.extend_from_slice(&proc_name);
            self.bogus_comment(&lead);
            return true;
        }
        let proc_name = s(&proc_name);
        let mut data = vec![];
        while !(self.scanner.current() == Some(b'?') && self.scanner.peek() == Some(b'>')) {
            if let Some(c) = self.scanner.current() {
                data.push(c);
            }
            if self.scanner.next().is_none() {
                self.parse_error("Unexpected EOF in processing instruction.");
                self.events.processing_instruction(&proc_name, Some(&s(&data)));
                return true;
            }
        }
        self.scanner.consume(2);
        self.events.processing_instruction(&proc_name, Some(&s(&data)));
        true
    }

    fn read_until_sequence(&mut self, sequence: &[u8]) -> Vec<u8> {
        let mut buffer = vec![];
        let first = &sequence[..1];
        while self.scanner.current().is_some() {
            if let Some(t) = self.scanner.chars_until(first) {
                buffer.extend_from_slice(&t);
            }
            if self.scanner.sequence_matches(sequence, false) {
                return buffer;
            }
            if let Some(c) = self.scanner.current() {
                buffer.push(c);
            }
            self.scanner.consume(1);
        }
        self.parse_error("Unexpected EOF during text read.");
        buffer
    }

    fn flush_buffer(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.text);
        self.events.text(&s(&text));
    }

    fn buffer(&mut self, str: &[u8]) {
        self.text.extend_from_slice(str);
    }

    /// Tokenizer::parseError(): reports with the scanner's line and column
    fn parse_error(&mut self, msg: &str) {
        let line = self.scanner.current_line();
        let col = self.scanner.column_offset();
        self.events.parse_error(msg, line, col);
    }

    fn decode_character_reference(&mut self, in_attribute: bool) -> String {
        let tok = self.scanner.next();
        let start = self.scanner.position();
        let Some(c) = tok else { return "&".into() };
        if matches!(c, b'\t' | b'\n' | 0x0C | b' ' | b'&' | b'<') {
            return "&".into();
        }
        let entity: String;
        if c == b'#' {
            let tok = self.scanner.next();
            let Some(c) = tok else {
                self.parse_error("Expected &#DEC; &#HEX;, got EOF");
                self.scanner.unconsume(1);
                return "&".into();
            };
            if c == b'x' || c == b'X' {
                let tok = self.scanner.next();
                let hex = self.scanner.get_hex().unwrap_or_default();
                // PHP empty(): "" and "0"
                if hex.is_empty() || hex == b"0" {
                    self.parse_error(&format!("Expected &#xHEX;, got &#x{}", t(tok)));
                    self.scanner.unconsume(2);
                    return "&".into();
                }
                entity = character_reference::lookup_hex(&s(&hex));
            } else {
                let Some(numeric) = self.scanner.get_numeric() else {
                    self.parse_error(&format!("Expected &#DIGITS;, got &#{}", t(tok)));
                    self.scanner.unconsume(2);
                    return "&".into();
                };
                entity = character_reference::lookup_decimal(&s(&numeric));
            }
        } else if c == b'=' && in_attribute {
            return "&".into();
        } else {
            let cname = s(&self.scanner.get_ascii_alpha_num().unwrap_or_default());
            match character_reference::lookup_name(&cname) {
                Some(e) => entity = e.to_string(),
                None => {
                    if !in_attribute || cname.is_empty() {
                        self.parse_error(&format!("No match in entity table for '{cname}'"));
                    }
                    let n = self.scanner.position() - start;
                    self.scanner.unconsume(n);
                    return "&".into();
                }
            }
        }
        let tok = self.scanner.current();
        if tok == Some(b';') {
            self.scanner.consume(1);
            return entity;
        }
        let n = self.scanner.position() - start;
        self.scanner.unconsume(n);
        self.parse_error(&format!("Expected &ENTITY;, got &ENTITY{} (no trailing ;) ", t(tok)));
        "&".into()
    }
}
