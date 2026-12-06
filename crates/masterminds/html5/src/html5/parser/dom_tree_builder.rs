//! `Masterminds\HTML5\Parser\DOMTreeBuilder`: builds a DOM (PHP DOMDocument semantics, including
//! libxml's namespace declarations) from the Tokenizer's events.

use std::collections::HashMap;

use super::event_handler::EventHandler;
use super::tree_building_rules::TreeBuildingRules;
use crate::dom::{DOCUMENT, Dom, NodeData, NodeId};
use crate::html5::Options;
use crate::html5::elements::{self as el, AUTOCLOSE_P, BLOCK_ONLY_INLINE, BLOCK_TAG, VOID_TAG};
use crate::html5::instruction_processor::InstructionProcessor;

/// `DOMTreeBuilder::NAMESPACE_HTML`.
pub const NAMESPACE_HTML: &str = "http://www.w3.org/1999/xhtml";
/// `DOMTreeBuilder::NAMESPACE_MATHML`.
pub const NAMESPACE_MATHML: &str = "http://www.w3.org/1998/Math/MathML";
/// `DOMTreeBuilder::NAMESPACE_SVG`.
pub const NAMESPACE_SVG: &str = "http://www.w3.org/2000/svg";
/// `DOMTreeBuilder::NAMESPACE_XLINK`.
pub const NAMESPACE_XLINK: &str = "http://www.w3.org/1999/xlink";
/// `DOMTreeBuilder::NAMESPACE_XML`.
pub const NAMESPACE_XML: &str = "http://www.w3.org/XML/1998/namespace";
/// `DOMTreeBuilder::NAMESPACE_XMLNS`.
pub const NAMESPACE_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

/// `DOMTreeBuilder::OPT_DISABLE_HTML_NS`.
pub const OPT_DISABLE_HTML_NS: &str = "disable_html_ns";
/// `DOMTreeBuilder::OPT_TARGET_DOC`.
pub const OPT_TARGET_DOC: &str = "target_document";
/// `DOMTreeBuilder::OPT_IMPLICIT_NS`.
pub const OPT_IMPLICIT_NS: &str = "implicit_namespaces";

/// `DOMTreeBuilder::IM_INITIAL`.
pub const IM_INITIAL: u32 = 0;
/// `DOMTreeBuilder::IM_BEFORE_HTML`.
pub const IM_BEFORE_HTML: u32 = 1;
/// `DOMTreeBuilder::IM_BEFORE_HEAD`.
pub const IM_BEFORE_HEAD: u32 = 2;
/// `DOMTreeBuilder::IM_IN_HEAD`.
pub const IM_IN_HEAD: u32 = 3;
/// `DOMTreeBuilder::IM_IN_HEAD_NOSCRIPT`.
pub const IM_IN_HEAD_NOSCRIPT: u32 = 4;
/// `DOMTreeBuilder::IM_AFTER_HEAD`.
pub const IM_AFTER_HEAD: u32 = 5;
/// `DOMTreeBuilder::IM_IN_BODY`.
pub const IM_IN_BODY: u32 = 6;
/// `DOMTreeBuilder::IM_TEXT`.
pub const IM_TEXT: u32 = 7;
/// `DOMTreeBuilder::IM_IN_TABLE`.
pub const IM_IN_TABLE: u32 = 8;
/// `DOMTreeBuilder::IM_IN_TABLE_TEXT`.
pub const IM_IN_TABLE_TEXT: u32 = 9;
/// `DOMTreeBuilder::IM_IN_CAPTION`.
pub const IM_IN_CAPTION: u32 = 10;
/// `DOMTreeBuilder::IM_IN_COLUMN_GROUP`.
pub const IM_IN_COLUMN_GROUP: u32 = 11;
/// `DOMTreeBuilder::IM_IN_TABLE_BODY`.
pub const IM_IN_TABLE_BODY: u32 = 12;
/// `DOMTreeBuilder::IM_IN_ROW`.
pub const IM_IN_ROW: u32 = 13;
/// `DOMTreeBuilder::IM_IN_CELL`.
pub const IM_IN_CELL: u32 = 14;
/// `DOMTreeBuilder::IM_IN_SELECT`.
pub const IM_IN_SELECT: u32 = 15;
/// `DOMTreeBuilder::IM_IN_SELECT_IN_TABLE`.
pub const IM_IN_SELECT_IN_TABLE: u32 = 16;
/// `DOMTreeBuilder::IM_AFTER_BODY`.
pub const IM_AFTER_BODY: u32 = 17;
/// `DOMTreeBuilder::IM_IN_FRAMESET`.
pub const IM_IN_FRAMESET: u32 = 18;
/// `DOMTreeBuilder::IM_AFTER_FRAMESET`.
pub const IM_AFTER_FRAMESET: u32 = 19;
/// `DOMTreeBuilder::IM_AFTER_AFTER_BODY`.
pub const IM_AFTER_AFTER_BODY: u32 = 20;
/// `DOMTreeBuilder::IM_AFTER_AFTER_FRAMESET`.
pub const IM_AFTER_AFTER_FRAMESET: u32 = 21;
/// `DOMTreeBuilder::IM_IN_SVG`.
pub const IM_IN_SVG: u32 = 22;
/// `DOMTreeBuilder::IM_IN_MATHML`.
pub const IM_IN_MATHML: u32 = 23;

const NS_ROOTS: &[(&str, &str)] = &[("html", NAMESPACE_HTML), ("svg", NAMESPACE_SVG), ("math", NAMESPACE_MATHML)];

/// An ordered PHP array prefix => namespace URI
type NsMap = Vec<(String, String)>;

fn ns_get<'m>(map: &'m NsMap, prefix: &str) -> Option<&'m str> {
    map.iter().find(|(p, _)| p == prefix).map(|(_, u)| u.as_str())
}

/// `[$prefix => $uri] + $map`
fn ns_union(prefix: &str, uri: &str, map: &NsMap) -> NsMap {
    let mut out = vec![(prefix.to_string(), uri.to_string())];
    out.extend(map.iter().filter(|(p, _)| p != prefix).cloned());
    out
}

/// `Masterminds\HTML5\Parser\DOMTreeBuilder`.
pub struct DOMTreeBuilder {
    options: Options,
    ns_stack: Vec<NsMap>,
    pushes: HashMap<NodeId, usize>,
    current: NodeId,
    rules: TreeBuildingRules,
    doc: Dom,
    frag: Option<NodeId>,
    processor: Option<Box<dyn InstructionProcessor>>,
    insert_mode: u32,
    only_inline: Option<String>,
    quirks: bool,
    errors: Vec<String>,
}

impl DOMTreeBuilder {
    /// DOMTreeBuilder::__construct($isFragment, $options)
    pub fn new(is_fragment: bool, options: &Options) -> Self {
        // DOMImplementation::createDocument(null, '', createDocumentType('html'))
        let mut doc = Dom::new();
        let dt = doc.create(NodeData::DocumentType { name: "html".into() });
        doc.append(DOCUMENT, dt);
        let mut implicit: NsMap = options.implicit_namespaces.clone();
        for (p, u) in [("", NAMESPACE_HTML), ("xml", NAMESPACE_XML), ("xmlns", NAMESPACE_XMLNS), ("xlink", NAMESPACE_XLINK)] {
            if ns_get(&implicit, p).is_none() {
                implicit.push((p.into(), u.into()));
            }
        }
        let mut b = DOMTreeBuilder {
            options: options.clone(),
            ns_stack: vec![implicit],
            pushes: HashMap::new(),
            current: DOCUMENT,
            rules: TreeBuildingRules,
            doc,
            frag: None,
            processor: None,
            insert_mode: IM_INITIAL,
            only_inline: None,
            quirks: true,
            errors: vec![],
        };
        if is_fragment {
            b.insert_mode = IM_IN_BODY;
            let frag = b.doc.create(NodeData::DocumentFragment);
            b.frag = Some(frag);
            b.current = frag;
        }
        b
    }

    /// DOMTreeBuilder::document()
    pub fn document(self) -> Dom {
        self.doc
    }

    /// DOMTreeBuilder::fragment(): the document owning the fragment and the fragment node
    pub fn fragment(self) -> (Dom, NodeId) {
        let frag = self.frag.unwrap_or(DOCUMENT);
        (self.doc, frag)
    }

    /// DOMTreeBuilder::setInstructionProcessor().
    pub fn set_instruction_processor(&mut self, proc_: Box<dyn InstructionProcessor>) {
        self.processor = Some(proc_);
    }

    /// DOMTreeBuilder::getErrors().
    pub fn get_errors(&self) -> Vec<String> {
        self.errors.clone()
    }

    /// Whether the document is in quirks mode.
    pub fn quirks(&self) -> bool {
        self.quirks
    }

    fn normalize_tag_name(&self, tag_name: &str) -> String {
        tag_name.to_string()
    }

    /// DOMDocument::createElement() / createElementNS() / the xmlns import workaround.
    /// Err = DOMException.
    fn create_element(&mut self, lname: &str, needs_workaround: Option<&str>) -> Result<NodeId, ()> {
        let prefix = match lname.find(':') {
            Some(p) if p > 0 => &lname[..p],
            _ => "",
        };
        if let Some(default_ns) = needs_workaround {
            // loadXML("<$lname xmlns=\"…\" [xmlns:$prefix=\"…\"]/>") and importNode()
            if !validate_qname(lname) && !validate_name(lname) {
                return Err(());
            }
            let mut ns_defs = vec![];
            if !default_ns.is_empty() {
                ns_defs.push((None, default_ns.to_string()));
            }
            let mut ns = if default_ns.is_empty() { None } else { Some(default_ns.to_string()) };
            if !prefix.is_empty() {
                ns = None;
                if let Some(u) = ns_get(&self.ns_stack[0], prefix) {
                    ns_defs.push((Some(prefix.to_string()), u.to_string()));
                    ns = Some(u.to_string());
                }
            }
            let id = self.doc.create(NodeData::Element { name: lname.to_string(), attrs: vec![], ns, ns_defs });
            return Ok(id);
        }
        let ns = ns_get(&self.ns_stack[0], prefix).map(str::to_string);
        match ns {
            Some(uri) if !(prefix.is_empty() && self.options.disable_html_ns) => {
                if !validate_qname(lname) || !ns_name_allowed(prefix, lname, &uri) {
                    return Err(());
                }
                let ns_defs = if uri == NAMESPACE_XML {
                    vec![]
                } else {
                    vec![(if prefix.is_empty() { None } else { Some(prefix.to_string()) }, uri.clone())]
                };
                Ok(self.doc.create(NodeData::Element { name: lname.to_string(), attrs: vec![], ns: Some(uri), ns_defs }))
            }
            _ => {
                if !validate_name(lname) {
                    return Err(());
                }
                Ok(self.doc.create_element(lname, vec![]))
            }
        }
    }

    /// DOMElement::setAttribute() / setAttributeNS(). Err = DOMException.
    fn set_attribute(&mut self, ele: NodeId, a_name: &str, a_val: &str) -> Result<(), ()> {
        let prefix = match a_name.find(':') {
            Some(p) if p > 0 => Some(&a_name[..p]),
            _ => None,
        };
        let value = c_str(a_val);
        let ns = match prefix {
            Some("xmlns") => Some(NAMESPACE_XMLNS.to_string()),
            Some(p) => ns_get(&self.ns_stack[0], p).map(str::to_string),
            None => None,
        };
        let NodeData::Element { attrs, ns_defs, .. } = &mut self.doc.nodes[ele].data else { return Err(()) };
        match (prefix, ns) {
            (Some(p), Some(uri)) => {
                if !validate_qname(a_name) || !ns_name_allowed(p, a_name, &uri) {
                    return Err(());
                }
                let local = &a_name[p.len() + 1..];
                if uri == NAMESPACE_XMLNS {
                    // a namespace declaration, not an attribute
                    match ns_defs.iter_mut().find(|(q, _)| q.as_deref() == Some(local)) {
                        Some(d) => d.1 = value,
                        None => ns_defs.push((Some(local.to_string()), value)),
                    }
                    return Ok(());
                }
                if uri != NAMESPACE_XML && !ns_defs.iter().any(|(q, h)| q.is_some() && *h == uri) {
                    ns_defs.push((Some(p.to_string()), uri));
                }
            }
            _ => {
                if !validate_name(a_name) {
                    return Err(());
                }
            }
        }
        match attrs.iter_mut().find(|(k, _)| k == a_name) {
            Some(a) => a.1 = value,
            None => attrs.push((a_name.to_string(), value)),
        }
        Ok(())
    }

    /// DOMNode::appendChild() with PHP's namespace reconciliation (dom_reconcile_ns):
    /// declarations an ancestor already provides are dropped from the inserted element.
    fn append_child(&mut self, parent: NodeId, child: NodeId) {
        self.doc.append(parent, child);
        self.reconcile_ns(child);
    }

    fn reconcile_ns(&mut self, child: NodeId) {
        let Some(parent) = self.doc.parent(child) else { return };
        let in_scope = self.doc.ns_in_scope(parent);
        if let NodeData::Element { ns_defs, .. } = &mut self.doc.nodes[child].data {
            ns_defs.retain(|(prefix, href)| {
                let found = in_scope.iter().find(|(_, h)| h == href);
                !matches!(found, Some((p, _)) if prefix.is_none() || p == prefix)
            });
        }
    }

    /// DOMTreeBuilder::autoclose()
    fn autoclose(&mut self, tag_name: &str) -> bool {
        let mut working = Some(self.current);
        while let Some(w) = working {
            let Some(name) = self.doc.tag_name(w) else { return false };
            if name == tag_name {
                self.current = self.doc.parent(w).unwrap_or(DOCUMENT);
                return true;
            }
            if tag_name == "p" && w != self.current && el::is_a(name, AUTOCLOSE_P) {
                return false;
            }
            working = self.doc.parent(w);
        }
        false
    }

    /// DOMTreeBuilder::isAncestor()
    pub fn is_ancestor(&self, tag_name: &str) -> bool {
        let mut candidate = Some(self.current);
        while let Some(c) = candidate {
            let Some(name) = self.doc.tag_name(c) else { return false };
            if name == tag_name {
                return true;
            }
            candidate = self.doc.parent(c);
        }
        false
    }

    /// DOMTreeBuilder::isParent()
    pub fn is_parent(&self, tag_name: &str) -> bool {
        self.doc.tag_name(self.current) == Some(tag_name)
    }
}

impl EventHandler for DOMTreeBuilder {
    fn doctype(&mut self, name: &str, _id_type: i32, _id: Option<&str>, quirks: bool) {
        self.quirks = quirks;
        if self.insert_mode > IM_INITIAL {
            self.parse_error(&format!("Illegal placement of DOCTYPE tag. Ignoring: {name}"), 0, 0);
            return;
        }
        self.insert_mode = IM_BEFORE_HTML;
    }

    fn start_tag(&mut self, name: &str, attributes: Vec<(String, Option<String>)>, self_closing: bool) -> u32 {
        let mut self_closing = self_closing;
        let mut lname = self.normalize_tag_name(name);
        let mut name = name.to_string();
        if self.doc.document_element().is_none() && name != "html" && self.frag.is_none() {
            self.start_tag("html", vec![], false);
        }
        if self.insert_mode == IM_INITIAL {
            self.quirks = true;
            self.parse_error("No DOCTYPE specified.", 0, 0);
        }
        if name == "image" && !(self.insert_mode == IM_IN_SVG || self.insert_mode == IM_IN_MATHML) {
            name = "img".into();
        }
        if self.insert_mode >= IM_IN_BODY && el::is_a(&name, AUTOCLOSE_P) {
            self.autoclose("p");
        }
        match name.as_str() {
            "html" => self.insert_mode = IM_BEFORE_HEAD,
            "head" => {
                if self.insert_mode > IM_BEFORE_HEAD {
                    self.parse_error("Unexpected head tag outside of head context.", 0, 0);
                } else {
                    self.insert_mode = IM_IN_HEAD;
                }
            }
            "body" => self.insert_mode = IM_IN_BODY,
            "svg" => self.insert_mode = IM_IN_SVG,
            "math" => self.insert_mode = IM_IN_MATHML,
            "noscript" => {
                if self.insert_mode == IM_IN_HEAD {
                    self.insert_mode = IM_IN_HEAD_NOSCRIPT;
                }
            }
            _ => {}
        }
        if self.insert_mode == IM_IN_SVG {
            lname = el::normalize_svg_element(&lname);
        }
        let mut pushes = 0;
        if let Some((_, root_ns)) = NS_ROOTS.iter().find(|(n, _)| *n == lname) {
            if ns_get(&self.ns_stack[0], "") != Some(root_ns) {
                let top = ns_union("", root_ns, &self.ns_stack[0]);
                self.ns_stack.insert(0, top);
                pushes += 1;
            }
        }
        let mut needs_workaround: Option<String> = None;
        if self.options.xml_namespaces {
            for (a_name, a_val) in &attributes {
                let a_val = a_val.clone().unwrap_or_default();
                if a_name == "xmlns" {
                    needs_workaround = Some(a_val.clone());
                    let top = ns_union("", &a_val, &self.ns_stack[0]);
                    self.ns_stack.insert(0, top);
                    pushes += 1;
                } else if let Some(pos) = a_name.find(':').filter(|&p| p > 0) {
                    if &a_name[..pos] == "xmlns" {
                        let top = ns_union(&a_name[pos + 1..], &a_val, &self.ns_stack[0]);
                        self.ns_stack.insert(0, top);
                        pushes += 1;
                    }
                }
            }
        }
        if let Some(oi) = self.only_inline.clone() {
            if el::is_a(&lname, BLOCK_TAG) {
                self.autoclose(&oi);
                self.only_inline = None;
            }
        }
        if self.doc.is_element(self.current) {
            if let Some(parents) = el::optional_end_parents_to_close(&lname) {
                for parent_el_name in parents {
                    if self.doc.is_element(self.current) && self.doc.tag_name(self.current) == Some(*parent_el_name) {
                        self.autoclose(parent_el_name);
                    }
                }
            }
        }
        let ele = match self.create_element(&lname, needs_workaround.as_deref()) {
            Ok(e) => e,
            Err(()) => {
                self.parse_error(&format!("Illegal tag name or namespace: <{lname}>. Replaced with <invalid>."), 0, 0);
                self.doc.create_element("invalid", vec![])
            }
        };
        if el::is_a(&lname, BLOCK_ONLY_INLINE) {
            self.only_inline = Some(lname.clone());
        }
        if pushes > 0 && !el::is_a(&name, VOID_TAG) {
            self.pushes.insert(ele, pushes);
        }
        for (a_name, a_val) in attributes {
            if a_name == "xmlns" {
                continue;
            }
            let a_name = if self.insert_mode == IM_IN_SVG {
                el::normalize_svg_attribute(&a_name)
            } else if self.insert_mode == IM_IN_MATHML {
                el::normalize_mathml_attribute(&a_name)
            } else {
                a_name
            };
            if self.set_attribute(ele, &a_name, &a_val.unwrap_or_default()).is_err() {
                self.parse_error(&format!("Illegal attribute name for tag {name}. Ignoring: {a_name}"), 0, 0);
                continue;
            }
        }
        if self.frag != Some(self.current) && self.rules.has_rules(&name) {
            // TreeBuildingRules::evaluate() appends (to current or its parent)
            self.current = self.rules.evaluate(&mut self.doc, ele, self.current);
            self.reconcile_ns(ele);
        } else {
            let cur = self.current;
            self.append_child(cur, ele);
            if !el::is_a(&name, VOID_TAG) {
                self.current = ele;
            }
            if el::is_html5_element(&name) {
                self_closing = false;
            }
        }
        if self.insert_mode <= IM_BEFORE_HEAD && name != "head" && name != "html" {
            self.insert_mode = IM_IN_BODY;
        }
        if pushes > 0 && el::is_a(&name, VOID_TAG) {
            for _ in 0..pushes {
                self.ns_stack.remove(0);
            }
        }
        if self_closing {
            self.end_tag(&name);
        }
        el::element(&name)
    }

    fn end_tag(&mut self, name: &str) {
        let mut lname = self.normalize_tag_name(name);
        if name == "br" {
            self.parse_error("Closing tag encountered for void element br.", 0, 0);
            self.start_tag("br", vec![], false);
        } else if el::is_a(name, VOID_TAG) {
            return;
        }
        if self.insert_mode <= IM_BEFORE_HTML {
            if matches!(name, "html" | "br" | "head" | "title") {
                self.start_tag("html", vec![], false);
                self.end_tag(name);
                self.insert_mode = IM_BEFORE_HEAD;
                return;
            }
            self.parse_error("Illegal closing tag at global scope.", 0, 0);
            return;
        }
        if self.insert_mode == IM_IN_SVG {
            lname = el::normalize_svg_element(&lname);
        }
        let cid = self.current;
        if lname == "html" {
            return;
        }
        if let Some(n) = self.pushes.remove(&cid) {
            for _ in 0..n {
                self.ns_stack.remove(0);
            }
        }
        if !self.autoclose(&lname) {
            self.parse_error(&format!("Could not find closing tag for {lname}"), 0, 0);
        }
        match lname.as_str() {
            "head" => self.insert_mode = IM_AFTER_HEAD,
            "body" => self.insert_mode = IM_AFTER_BODY,
            "svg" | "mathml" => self.insert_mode = IM_IN_BODY,
            _ => {}
        }
    }

    fn comment(&mut self, cdata: &str) {
        let node = self.doc.create(NodeData::Comment(c_str(cdata)));
        self.doc.append(self.current, node);
    }

    fn text(&mut self, data: &str) {
        if self.insert_mode < IM_IN_HEAD {
            let data_tmp = data.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C'));
            // PHP empty(): "" and "0"
            if !data_tmp.is_empty() && data_tmp != "0" {
                self.parse_error(&format!("Unexpected text. Ignoring: {data_tmp}"), 0, 0);
            }
            return;
        }
        let node = self.doc.create(NodeData::Text(c_str(data)));
        self.doc.append(self.current, node);
    }

    fn eof(&mut self) {}

    fn parse_error(&mut self, msg: &str, line: usize, col: usize) {
        self.errors.push(format!("Line {line}, Col {col}: {msg}"));
    }

    fn cdata(&mut self, data: &str) {
        let node = self.doc.create(NodeData::Cdata(data.to_string()));
        self.doc.append(self.current, node);
    }

    fn processing_instruction(&mut self, name: &str, data: Option<&str>) {
        if self.insert_mode == IM_INITIAL && name.eq_ignore_ascii_case("xml") {
            return;
        }
        if let Some(mut p) = self.processor.take() {
            let res = p.process(&mut self.doc, self.current, name, data.unwrap_or(""));
            self.processor = Some(p);
            if let Some(r) = res {
                self.current = r;
            }
            return;
        }
        let node = self.doc.create(NodeData::Pi { target: name.to_string(), data: c_str(data.unwrap_or("")) });
        self.doc.append(self.current, node);
    }
}

/// libxml stores node content as C strings: everything after a NUL byte is lost
fn c_str(s: &str) -> String {
    match s.find('\0') {
        Some(i) => s[..i].to_string(),
        None => s.to_string(),
    }
}

/// libxml IS_LETTER (XML 1.0 4th edition BaseChar | Ideographic; approximated by Unicode
/// alphabetic outside ASCII)
fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || (c as u32 >= 0xC0 && c.is_alphabetic() && c != '\u{D7}' && c != '\u{F7}')
}

fn is_name_char(c: char) -> bool {
    is_letter(c) || c.is_ascii_digit() || matches!(c, '.' | '-' | '_' | '\u{B7}') || (c as u32 >= 0x300 && c.is_numeric())
}

/// xmlValidateName(): an XML Name (colons allowed)
fn validate_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if is_letter(c) || c == '_' || c == ':' => {}
        _ => return false,
    }
    chars.all(|c| is_name_char(c) || c == ':')
}

fn validate_ncname(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if is_letter(c) || c == '_' => {}
        _ => return false,
    }
    chars.all(is_name_char)
}

/// xmlValidateQName(): NCName (':' NCName)?
fn validate_qname(name: &str) -> bool {
    match name.split_once(':') {
        Some((p, l)) => validate_ncname(p) && validate_ncname(l),
        None => validate_ncname(name),
    }
}

/// dom_check_qname()/namespace checks of createElementNS() and setAttributeNS()
fn ns_name_allowed(prefix: &str, qname: &str, uri: &str) -> bool {
    if prefix == "xml" && uri != NAMESPACE_XML {
        return false;
    }
    if prefix == "xmlns" && uri != NAMESPACE_XMLNS {
        return false;
    }
    if uri == NAMESPACE_XMLNS && prefix != "xmlns" && qname != "xmlns" {
        return false;
    }
    true
}
