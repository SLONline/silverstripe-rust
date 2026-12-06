//! `Symfony\Component\DomCrawler\Crawler` – a list of nodes of an HTML or XML document: XPath filtering
//! (relative to the nodes), traversal (eq, slice, siblings, children, ancestors …), attributes, text and
//! HTML of the nodes, and the Link, Image and Form of a node.
//!
//! The HTML is parsed the way PHP 8.4+ does it: with the HTML5 algorithm (Dom\HTMLDocument, here
//! html5ever), without the HTML namespace, its document element copied to a DOMDocument (the html5
//! crate's arena DOM, whose saveHTML() is libxml's serializer). XML is parsed with the html5 crate's XML
//! parser (DOMDocument::loadXML()). The CSS selector methods
//! (filter, matches, closest, children($selector)) need symfony/css-selector, which the installation
//! does not have: they fail with the LogicException PHP throws.
//!
//! PHP's exceptions are the Err strings. A PHP DOMNode is an XNode of the crawler's document.

use std::rc::Rc;

use html5::dom::{Dom, NodeData, NodeId, DOCUMENT};
use html5::xpath::{self, Value, XNode};
use regex::Regex;

use super::abstract_uri_element::check_base;
use super::field::SetValue;
use super::form::Form;
use super::image::Image;
use super::link::Link;
use super::uri_resolver::UriResolver;

const EMPTY_LIST: &str = "The current node list is empty.";
const NO_CSS_SELECTOR: &str = "To filter with a CSS selector, install the CssSelector component (\"composer require symfony/css-selector\"). Or use filterXpath instead.";

/// evaluate(): the values of the expression for every node, or a Crawler when the first is a node list
pub enum Evaluated {
    /// The values of the expression, one for each node.
    Values(Vec<Value>),
    /// The nodes the expression selected.
    Crawler(Crawler),
}

/// extract(): the value of the only attribute, or the values of all of them, for every node
#[derive(Clone, Debug, PartialEq)]
pub enum Extracted {
    /// The value of the only attribute asked for.
    One(String),
    /// The values of the attributes asked for, in order.
    Many(Vec<String>),
}

/// $siblingDir of sibling()
#[derive(Clone, Copy, PartialEq)]
enum SiblingDir {
    Next,
    Previous,
}

/// `Symfony\Component\DomCrawler\Crawler`: a list of nodes of a document, with the methods that filter and read them.
#[derive(Clone)]
pub struct Crawler {
    default_namespace_prefix: String,
    namespaces: Vec<(String, String)>,
    base_href: Option<String>,
    dom: Option<Rc<Dom>>,
    nodes: Vec<XNode>,
    is_html: bool,
    uri: Option<String>,
}

impl Crawler {
    /// new Crawler($html, $uri, $baseHref): the content is added with addContent()
    pub fn new(content: Option<&str>, uri: Option<&str>, base_href: Option<&str>) -> Result<Crawler, String> {
        let mut c = Self::empty(uri, base_href);
        if let Some(content) = content {
            c.add_content(content, None)?;
        }
        Ok(c)
    }

    /// new Crawler(null, $uri, $baseHref): `$this->baseHref = $baseHref ?: $uri`
    fn empty(uri: Option<&str>, base_href: Option<&str>) -> Crawler {
        Crawler {
            default_namespace_prefix: "default".into(),
            namespaces: vec![],
            base_href: base_href.filter(|b| !b.is_empty() && *b != "0").or(uri).map(str::to_string),
            dom: None,
            nodes: vec![],
            is_html: true,
            uri: uri.map(str::to_string),
        }
    }

    /// getUri()
    pub fn get_uri(&self) -> Option<&str> {
        self.uri.as_deref()
    }

    /// getBaseHref()
    pub fn get_base_href(&self) -> Option<&str> {
        self.base_href.as_deref()
    }

    /// the document
    pub fn dom(&self) -> Option<&Dom> {
        self.dom.as_deref()
    }

    /// clear()
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.dom = None;
    }

    /// addContent($content, $type): HTML or XML by the type (XML when the content starts with `<?xml`),
    /// in the charset of its `<meta charset>`; other types add nothing
    pub fn add_content(&mut self, content: &str, type_: Option<&str>) -> Result<(), String> {
        let type_ = match type_ {
            Some(t) if !t.is_empty() && t != "0" => t,
            _ if content.starts_with("<?xml") => "application/xml",
            _ => "text/html",
        };
        // DOM only for HTML/XML content
        let Some(xml_matches) = Regex::new(r"(?i)(x|ht)ml").unwrap().captures(type_) else { return Ok(()) };
        let is_xml = &xml_matches[1] == "x";

        // http://www.w3.org/TR/encoding/#encodings
        // http://www.w3.org/TR/REC-xml/#NT-EncName
        let mut charset = "UTF-8".to_string();
        let meta = Regex::new(r#"(?i)(<meta[^>]+charset *= *["']?)([a-zA-Z\-0-9_:.]+)"#).unwrap();
        let content = meta
            .replacen(content, 1, |m: &regex::Captures| {
                // convertToHtmlEntities('charset=', $m[2]) leaves 'charset=' as it is in every charset
                // but the multi-byte UTF-16/UTF-32 ones
                if !is_wide_charset(&m[2]) {
                    charset = m[2].to_string();
                }
                format!("{}{}", &m[1], charset)
            })
            .into_owned();

        if is_xml {
            self.add_xml_content(&content, &charset)
        } else {
            self.add_html_content(&content, &charset)
        }
    }

    /// addHtmlContent($content, $charset): the document, and the base href of its `<base href>`
    pub fn add_html_content(&mut self, content: &str, charset: &str) -> Result<(), String> {
        let content = decode_charset(content, charset);
        let dom = Rc::new(parse_html(&content));
        self.add_document(dom.clone())?;

        let base = self.filter_relative_xpath("descendant-or-self::base").extract(&["href"]).unwrap_or_default();
        let base_href = match base.first() {
            Some(Extracted::One(h)) => h.clone(),
            _ => String::new(),
        };
        if !base_href.is_empty() && base_href != "0" {
            self.base_href = match self.base_href.as_deref().filter(|b| !b.is_empty() && *b != "0") {
                // new Link(<a href>, $this->baseHref)->getUri()
                Some(current) => {
                    check_base(&base_href, Some(current))?;
                    Some(UriResolver::resolve(&base_href, Some(current))?)
                }
                None => Some(base_href),
            };
        }
        Ok(())
    }

    /// addXmlContent($content, $charset): the default namespace is removed when it is the only one
    /// (to make XPath expressions simpler); a malformed document adds no node
    pub fn add_xml_content(&mut self, content: &str, _charset: &str) -> Result<(), String> {
        let content = if !content.contains("xmlns:") { content.replace("xmlns", "ns") } else { content.to_string() };
        let dom = if content.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']).is_empty() { None } else { html5::xml::parse_xml(&content) };
        self.add_document(Rc::new(dom.unwrap_or_default()))?;
        self.is_html = false;
        Ok(())
    }

    /// addDocument($dom): its document element
    pub fn add_document(&mut self, dom: Rc<Dom>) -> Result<(), String> {
        match dom.document_element() {
            Some(root) => self.attach(dom, root),
            None => Ok(()),
        }
    }

    /// addNode($node) of a document: InvalidArgumentException for a node of another document than the
    /// crawler's
    fn attach(&mut self, dom: Rc<Dom>, node: NodeId) -> Result<(), String> {
        if let Some(current) = &self.dom {
            if !Rc::ptr_eq(current, &dom) {
                return Err("Attaching DOM nodes from multiple documents in the same crawler is forbidden.".into());
            }
        }
        self.dom.get_or_insert(dom);
        self.add_node(xpath::node(self.dom.as_ref().unwrap(), node));
        Ok(())
    }

    /// addNodeList($nodes) / addNodes($nodes): nodes of the crawler's document
    pub fn add_nodes(&mut self, nodes: &[XNode]) {
        for &n in nodes {
            self.add_node(n);
        }
    }

    /// addNode($node): a node of the crawler's document (the document itself stands for its document
    /// element); a node already in the list is not added again
    pub fn add_node(&mut self, node: XNode) {
        let node = match node {
            XNode::Root => match self.dom.as_ref().and_then(|d| d.document_element()) {
                Some(root) => XNode::Elem(root),
                None => return,
            },
            n => n,
        };
        // Don't add duplicate nodes in the Crawler
        if !self.nodes.contains(&node) {
            self.nodes.push(node);
        }
    }

    /// eq($position)
    pub fn eq(&self, position: usize) -> Crawler {
        self.create_sub_crawler(self.nodes.get(position).copied().into_iter().collect())
    }

    /// each($closure): the results of the closure for a crawler of every node and its position
    pub fn each<T>(&self, mut closure: impl FnMut(Crawler, usize) -> T) -> Vec<T> {
        self.nodes.iter().enumerate().map(|(i, &n)| closure(self.create_sub_crawler(vec![n]), i)).collect()
    }

    /// slice($offset, $length): array_slice() of the nodes
    pub fn slice(&self, offset: i64, length: Option<i64>) -> Crawler {
        let count = self.nodes.len() as i64;
        let start = if offset < 0 { (count + offset).max(0) } else { offset.min(count) };
        let end = match length {
            None => count,
            Some(l) if l < 0 => (count + l).max(start),
            Some(l) => (start + l).min(count),
        };
        self.create_sub_crawler(self.nodes[start as usize..end.max(start) as usize].to_vec())
    }

    /// reduce($closure): the nodes for which the closure does not return false
    pub fn reduce(&self, mut closure: impl FnMut(Crawler, usize) -> bool) -> Crawler {
        let nodes = self.nodes.iter().enumerate().filter(|&(i, &n)| closure(self.create_sub_crawler(vec![n]), i)).map(|(_, &n)| n).collect();
        self.create_sub_crawler(nodes)
    }

    /// first()
    pub fn first(&self) -> Crawler {
        self.eq(0)
    }

    /// last(): `eq(count - 1)`, nothing for an empty list
    pub fn last(&self) -> Crawler {
        match self.nodes.len() {
            0 => self.create_sub_crawler(vec![]),
            n => self.eq(n - 1),
        }
    }

    /// siblings(): the element siblings of the first node
    pub fn siblings(&self) -> Result<Crawler, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let first_child = Self::parent_node(dom, first).and_then(|p| dom.nodes[p].children.first().copied());
        // a node without parent: "Attempt to read property "firstChild" on null" in PHP
        let first_child = first_child.ok_or("Attempt to read property \"firstChild\" on null")?;
        Ok(self.create_sub_crawler(self.sibling(dom, first_child, SiblingDir::Next)))
    }

    /// matches($selector): false for an empty list, otherwise the CSS selector is needed
    pub fn matches(&self, _selector: &str) -> Result<bool, String> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        Err(NO_CSS_SELECTOR.into())
    }

    /// closest($selector): needs the CSS selector
    pub fn closest(&self, _selector: &str) -> Result<Option<Crawler>, String> {
        if self.nodes.is_empty() {
            return Err(EMPTY_LIST.into());
        }
        Err(NO_CSS_SELECTOR.into())
    }

    /// nextAll(): the following element siblings of the first node
    pub fn next_all(&self) -> Result<Crawler, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        Ok(self.create_sub_crawler(Self::node_id(first).map(|n| self.sibling(dom, n, SiblingDir::Next)).unwrap_or_default()))
    }

    /// previousAll(): the preceding element siblings of the first node, nearest first
    pub fn previous_all(&self) -> Result<Crawler, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        Ok(self.create_sub_crawler(Self::node_id(first).map(|n| self.sibling(dom, n, SiblingDir::Previous)).unwrap_or_default()))
    }

    /// ancestors(): the element ancestors of the first node, nearest first
    pub fn ancestors(&self) -> Result<Crawler, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let mut nodes = vec![];
        let mut node = Self::parent_node(dom, first);
        while let Some(n) = node {
            if dom.is_element(n) {
                nodes.push(XNode::Elem(n));
            }
            node = dom.parent(n);
        }
        Ok(self.create_sub_crawler(nodes))
    }

    /// children($selector): the child elements of the first node; a selector needs the CSS selector
    pub fn children(&self, selector: Option<&str>) -> Result<Crawler, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        if selector.is_some() {
            return Err(NO_CSS_SELECTOR.into());
        }
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let first_child = Self::first_child(dom, first);
        Ok(self.create_sub_crawler(first_child.map(|c| self.sibling(dom, c, SiblingDir::Next)).unwrap_or_default()))
    }

    /// attr($attribute, $default): the attribute of the first node, the default when it has none
    pub fn attr(&self, attribute: &str, default: Option<&str>) -> Result<Option<String>, String> {
        let Some(&first) = self.nodes.first() else {
            return match default {
                Some(d) => Ok(Some(d.to_string())),
                None => Err(EMPTY_LIST.into()),
            };
        };
        let dom = self.dom.as_ref().ok_or(EMPTY_LIST)?;
        match first {
            XNode::Elem(e) => Ok(dom.attr(e, attribute).map(str::to_string).or_else(|| default.map(str::to_string))),
            n => Err(format!("Call to undefined method {}::hasAttribute()", debug_type(dom, n))),
        }
    }

    /// nodeName(): the node name of the first node
    pub fn node_name(&self) -> Result<String, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        Ok(Self::dom_node_name(dom, first))
    }

    /// text($default, $normalizeWhitespace): the text content of the first node
    pub fn text(&self, default: Option<&str>, normalize_whitespace: bool) -> Result<String, String> {
        let Some(&first) = self.nodes.first() else {
            return default.map(str::to_string).ok_or_else(|| EMPTY_LIST.into());
        };
        let dom = self.dom.as_ref().ok_or(EMPTY_LIST)?;
        let text = Self::node_value(dom, first);
        if normalize_whitespace {
            return Ok(Self::normalize_whitespace(&text));
        }
        Ok(text)
    }

    /// innerText($normalizeWhitespace): the first direct text (or CDATA) child of the first node that is
    /// not only whitespace (any first one without normalizing)
    pub fn inner_text(&self, normalize_whitespace: bool) -> Result<String, String> {
        // an empty list: the foreach over the childNodes of null (with warnings) finds nothing
        let (Some(&first), Some(dom)) = (self.nodes.first(), self.dom.as_deref()) else { return Ok(String::new()) };
        // the child of an attribute is the text of its value
        let values: Vec<&str> = match first {
            XNode::Attr(..) => vec![],
            n => Self::child_nodes(dom, n)
                .into_iter()
                .filter_map(|c| match &dom.nodes[c].data {
                    NodeData::Text(value) | NodeData::Cdata(value) => Some(value.as_str()),
                    _ => None,
                })
                .collect(),
        };
        let attr_value = xpath::string_value(dom, first);
        let values = if let XNode::Attr(..) = first { vec![attr_value.as_str()] } else { values };
        for value in values {
            if !normalize_whitespace {
                return Ok(value.to_string());
            }
            if !php_trim(value).is_empty() {
                return Ok(Self::normalize_whitespace(value));
            }
        }
        Ok(String::new())
    }

    /// html($default): the HTML of the children of the first node (DOMDocument::saveHTML())
    pub fn html(&self, default: Option<&str>) -> Result<String, String> {
        let Some(&first) = self.nodes.first() else {
            return default.map(str::to_string).ok_or_else(|| EMPTY_LIST.into());
        };
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        if let XNode::Attr(..) = first {
            // the child of an attribute is the text of its value
            return Ok(escape_text(&xpath::string_value(dom, first)));
        }
        let mut html = String::new();
        for c in Self::child_nodes(dom, first) {
            html5::libxml::dump(dom, c, &mut html, &mut html5::libxml::escape_attr);
        }
        Ok(html)
    }

    /// outerHtml(): the HTML of the first node
    pub fn outer_html(&self) -> Result<String, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        Ok(match first {
            XNode::Attr(..) => {
                let name = xpath::name_of(dom, first);
                format!(" {}=\"{}\"", name, html5::libxml::escape_attr(&xpath::string_value(dom, first)))
            }
            XNode::Root => {
                let mut out = String::new();
                html5::libxml::dump(dom, DOCUMENT, &mut out, &mut html5::libxml::escape_attr);
                out
            }
            XNode::Elem(n) | XNode::Text(n) => {
                let mut out = String::new();
                html5::libxml::dump(dom, n, &mut out, &mut html5::libxml::escape_attr);
                out
            }
        })
    }

    /// evaluate($xpath): the expression evaluated for every node (not relativized); an invalid one is
    /// false (DOMXPath::evaluate() with a warning)
    pub fn evaluate(&self, xpath_expr: &str) -> Result<Evaluated, String> {
        let dom = self.dom.as_deref().ok_or("Cannot evaluate the expression on an uninitialized crawler.")?;
        let data: Vec<Value> = self.nodes.iter().map(|&n| xpath::evaluate(dom, xpath_expr, n).unwrap_or(Value::Bool(false))).collect();
        if let Some(Value::Nodes(_)) = data.first() {
            let mut nodes = vec![];
            for d in data {
                if let Value::Nodes(n) = d {
                    nodes.extend(n);
                }
            }
            return Ok(Evaluated::Crawler(self.create_sub_crawler(nodes)));
        }
        Ok(Evaluated::Values(data))
    }

    /// extract($attributes): the attributes (`_text` the text, `_name` the node name) of every node; an
    /// attribute of a node that is not an element is PHP's Error of the undefined getAttribute()
    pub fn extract(&self, attributes: &[&str]) -> Result<Vec<Extracted>, String> {
        let Some(dom) = self.dom.as_deref() else { return Ok(vec![]) };
        let mut data = vec![];
        for &node in &self.nodes {
            let mut elements = vec![];
            for &a in attributes {
                elements.push(match a {
                    "_text" => Self::node_value(dom, node),
                    "_name" => Self::dom_node_name(dom, node),
                    _ => match node {
                        XNode::Elem(e) => dom.attr(e, a).unwrap_or("").to_string(),
                        n => return Err(format!("Call to undefined method {}::getAttribute()", debug_type(dom, n))),
                    },
                });
            }
            data.push(if attributes.len() == 1 { Extracted::One(elements.remove(0)) } else { Extracted::Many(elements) });
        }
        Ok(data)
    }

    /// filterXPath($xpath): the expression evaluated relative to every node
    pub fn filter_xpath(&self, xpath: &str) -> Crawler {
        let xpath = Self::relativize(xpath);
        // If we dropped all expressions in the XPath while preparing it, there would be no match
        if xpath.is_empty() {
            return self.create_sub_crawler(vec![]);
        }
        self.filter_relative_xpath(&xpath)
    }

    /// filter($selector): needs the CSS selector
    pub fn filter(&self, _selector: &str) -> Result<Crawler, String> {
        Err(NO_CSS_SELECTOR.into())
    }

    /// selectLink($value): the links by their text or the alt of their image
    pub fn select_link(&self, value: &str) -> Crawler {
        let lit = Self::xpath_literal(&format!(" {value} "));
        self.filter_relative_xpath(&format!(
            "descendant-or-self::a[contains(concat(' ', normalize-space(string(.)), ' '), {lit}) or ./img[contains(concat(' ', normalize-space(string(@alt)), ' '), {lit})]]"
        ))
    }

    /// selectImage($value): the images by their alt
    pub fn select_image(&self, value: &str) -> Crawler {
        let xpath = format!("descendant-or-self::img[contains(normalize-space(string(@alt)), {})]", Self::xpath_literal(value));
        self.filter_relative_xpath(&xpath)
    }

    /// selectButton($value): the buttons by their text content, id, value, name or alt
    pub fn select_button(&self, value: &str) -> Crawler {
        let t = "translate(@type, \"ABCDEFGHIJKLMNOPQRSTUVWXYZ\", \"abcdefghijklmnopqrstuvwxyz\")";
        let padded = Self::xpath_literal(&format!(" {value} "));
        let exact = Self::xpath_literal(value);
        self.filter_relative_xpath(&format!(
            "descendant-or-self::input[((contains({t}, \"submit\") or contains({t}, \"button\")) and contains(concat(' ', normalize-space(string(@value)), ' '), {padded})) or (contains({t}, \"image\") and contains(concat(' ', normalize-space(string(@alt)), ' '), {padded})) or @id={exact} or @name={exact}] | descendant-or-self::button[contains(concat(' ', normalize-space(string(.)), ' '), {padded}) or contains(concat(' ', normalize-space(string(@value)), ' '), {padded}) or @id={exact} or @name={exact}]"
        ))
    }

    /// link($method): the Link of the first node
    pub fn link(&self, method: &str) -> Result<Link<'_>, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let node = self.element(dom, first, "The selected node should be instance of DOMElement, got \"{}\".")?;
        Link::new(dom, node, self.base_href.as_deref(), Some(method))
    }

    /// links(): the Links of all nodes
    pub fn links(&self) -> Result<Vec<Link<'_>>, String> {
        let Some(dom) = self.dom.as_deref() else { return Ok(vec![]) };
        self.nodes
            .iter()
            .map(|&n| {
                let node = self.element(dom, n, "The current node list should contain only DOMElement instances, \"{}\" found.")?;
                Link::new(dom, node, self.base_href.as_deref(), Some("get"))
            })
            .collect()
    }

    /// image(): the Image of the first node
    pub fn image(&self) -> Result<Image<'_>, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let node = self.element(dom, first, "The selected node should be instance of DOMElement, got \"{}\".")?;
        Image::new(dom, node, self.base_href.as_deref())
    }

    /// images(): the Images of all nodes
    pub fn images(&self) -> Result<Vec<Image<'_>>, String> {
        let Some(dom) = self.dom.as_deref() else { return Ok(vec![]) };
        self.nodes
            .iter()
            .map(|&n| {
                let node = self.element(dom, n, "The current node list should contain only DOMElement instances, \"{}\" found.")?;
                Image::new(dom, node, self.base_href.as_deref())
            })
            .collect()
    }

    /// form($values, $method): the Form of the first node
    pub fn form(&self, values: Option<Vec<(String, SetValue)>>, method: Option<&str>) -> Result<Form<'_>, String> {
        let first = *self.nodes.first().ok_or(EMPTY_LIST)?;
        let dom = self.dom.as_deref().ok_or(EMPTY_LIST)?;
        let node = self.element(dom, first, "The selected node should be instance of DOMElement, got \"{}\".")?;
        let mut form = Form::new(dom, node, self.uri.as_deref(), method, self.base_href.as_deref())?;
        if let Some(values) = values {
            form.set_values(values)?;
        }
        Ok(form)
    }

    /// setDefaultNamespacePrefix($prefix)
    pub fn set_default_namespace_prefix(&mut self, prefix: &str) {
        self.default_namespace_prefix = prefix.to_string();
    }

    /// registerNamespace($prefix, $namespace)
    pub fn register_namespace(&mut self, prefix: &str, namespace: &str) {
        match self.namespaces.iter_mut().find(|(p, _)| p == prefix) {
            Some(entry) => entry.1 = namespace.to_string(),
            None => self.namespaces.push((prefix.to_string(), namespace.to_string())),
        }
    }

    /// xpathLiteral($s): the string as an XPath literal (concat() when it has both quotes)
    pub fn xpath_literal(s: &str) -> String {
        xpath::xpath_literal(s)
    }

    /// getNode($position)
    pub fn get_node(&self, position: usize) -> Option<XNode> {
        self.nodes.get(position).copied()
    }

    /// count()
    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    /// getIterator(): the nodes
    pub fn nodes(&self) -> &[XNode] {
        &self.nodes
    }

    /// sibling($node, $siblingDir): the elements from the node on in the direction, without the first
    /// node of the list
    fn sibling(&self, dom: &Dom, node: NodeId, dir: SiblingDir) -> Vec<XNode> {
        let current = self.nodes.first().copied();
        let mut nodes = vec![];
        let mut node = Some(node);
        while let Some(n) = node {
            if dom.is_element(n) && Some(XNode::Elem(n)) != current {
                nodes.push(XNode::Elem(n));
            }
            node = match dir {
                SiblingDir::Next => dom.next_sibling(n),
                SiblingDir::Previous => previous_sibling(dom, n),
            };
        }
        nodes
    }

    /// the DOMElement of a node (InvalidArgumentException with its get_debug_type() otherwise)
    fn element(&self, dom: &Dom, node: XNode, message: &str) -> Result<NodeId, String> {
        match node {
            XNode::Elem(e) => Ok(e),
            n => Err(message.replace("{}", debug_type(dom, n))),
        }
    }

    /// createSubCrawler($nodes): the nodes with the crawler's document, URI, base href and namespaces
    fn create_sub_crawler(&self, nodes: Vec<XNode>) -> Crawler {
        let mut c = Self::empty(self.uri.as_deref(), self.base_href.as_deref());
        c.is_html = self.is_html;
        c.dom = self.dom.clone();
        c.namespaces = self.namespaces.clone();
        c.default_namespace_prefix = self.default_namespace_prefix.clone();
        c.add_nodes(&nodes);
        c
    }

    fn filter_relative_xpath(&self, xpath: &str) -> Crawler {
        let Some(dom) = &self.dom else { return self.create_sub_crawler(vec![]) };
        let mut found = vec![];
        for &n in &self.nodes {
            found.extend(xpath::query(dom, xpath, n).unwrap_or_default());
        }
        self.create_sub_crawler(found)
    }

    /// normalizeWhitespace(): runs of whitespace as one space, trimmed
    fn normalize_whitespace(s: &str) -> String {
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"[ \n\r\t\x0c]{2,}|[\n\r\t\x0c]").unwrap());
        re.replace_all(s, " ").trim_matches([' ', '\n', '\r', '\t', '\x0c']).to_string()
    }

    /// the DOM node id of a node (none for an attribute)
    fn node_id(node: XNode) -> Option<NodeId> {
        match node {
            XNode::Root => Some(DOCUMENT),
            XNode::Elem(n) | XNode::Text(n) => Some(n),
            XNode::Attr(..) => None,
        }
    }

    /// $node->parentNode (the element of an attribute)
    fn parent_node(dom: &Dom, node: XNode) -> Option<NodeId> {
        match node {
            XNode::Attr(e, _) => Some(e),
            n => dom.parent(Self::node_id(n)?),
        }
    }

    /// $node->childNodes
    fn child_nodes(dom: &Dom, node: XNode) -> Vec<NodeId> {
        Self::node_id(node).map(|n| dom.nodes[n].children.clone()).unwrap_or_default()
    }

    /// $node->firstChild
    fn first_child(dom: &Dom, node: XNode) -> Option<NodeId> {
        Self::child_nodes(dom, node).first().copied()
    }

    /// $node->nodeValue: the text content of an element, the value of an attribute or character data
    fn node_value(dom: &Dom, node: XNode) -> String {
        xpath::string_value(dom, node)
    }

    /// $node->nodeName
    fn dom_node_name(dom: &Dom, node: XNode) -> String {
        match node {
            XNode::Root => "#document".into(),
            XNode::Elem(_) | XNode::Attr(..) => xpath::name_of(dom, node),
            XNode::Text(t) => match &dom.nodes[t].data {
                NodeData::Text(_) => "#text".into(),
                NodeData::Cdata(_) => "#cdata-section".into(),
                NodeData::Comment(_) => "#comment".into(),
                NodeData::Pi { target, .. } => target.clone(),
                NodeData::DocumentType { name } => name.clone(),
                _ => String::new(),
            },
        }
    }

    /// relativize(): every expression of the union made relative to the crawler's nodes
    fn relativize(xpath: &str) -> String {
        let non_matching_expression = "a[name() = \"b\"]";
        let b = xpath.as_bytes();
        let len = b.len();
        let ws = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b);
        let mut expressions: Vec<String> = vec![];
        let mut opened_brackets = 0i32;
        let mut start = b.iter().take_while(|&&c| ws(c)).count();
        let mut i = start;
        while i <= len {
            while i < len && !matches!(b[i], b'"' | b'\'' | b'[' | b']' | b'|') {
                i += 1;
            }
            if i < len {
                match b[i] {
                    q @ (b'"' | b'\'') => {
                        match xpath[i + 1..].find(q as char) {
                            Some(e) => i = i + 1 + e,
                            None => return xpath.to_string(), // The XPath expression is invalid
                        }
                        i += 1;
                        continue;
                    }
                    b'[' => {
                        opened_brackets += 1;
                        i += 1;
                        continue;
                    }
                    b']' => {
                        opened_brackets -= 1;
                        i += 1;
                        continue;
                    }
                    _ => {}
                }
            }
            if opened_brackets != 0 {
                i += 1;
                continue;
            }
            let parenthesis = if start < len && b[start] == b'(' {
                // If the union is inside some braces, we need to preserve the opening braces and apply
                // the change only inside it.
                let j = 1 + b[start + 1..].iter().take_while(|&&c| c == b'(' || ws(c)).count();
                let p = xpath[start..start + j].to_string();
                start += j;
                p
            } else {
                String::new()
            };
            let mut expression = xpath[start.min(i)..i].trim_end_matches(|c: char| c.is_ascii() && ws(c as u8)).to_string();
            if let Some(rest) = expression.strip_prefix("self::*/") {
                expression = format!("./{rest}");
            }
            // add prefix before absolute element selector
            let other_axis = Regex::new(r"^(ancestor|ancestor-or-self|attribute|following|following-sibling|namespace|parent|preceding|preceding-sibling)::").unwrap();
            expression = if expression.is_empty() {
                non_matching_expression.to_string()
            } else if let Some(rest) = expression.strip_prefix("//") {
                format!("descendant-or-self::{rest}")
            } else if let Some(rest) = expression.strip_prefix(".//") {
                format!("descendant-or-self::{rest}")
            } else if let Some(rest) = expression.strip_prefix("./") {
                format!("self::{rest}")
            } else if let Some(rest) = expression.strip_prefix("child::") {
                format!("self::{rest}")
            } else if expression.starts_with('/') || expression.starts_with('.') || expression.starts_with("self::") {
                non_matching_expression.to_string()
            } else if let Some(rest) = expression.strip_prefix("descendant::") {
                format!("descendant-or-self::{rest}")
            } else if other_axis.is_match(&expression) {
                // the fake root has no parent, preceding or following nodes and also no attributes (even no namespace attributes)
                non_matching_expression.to_string()
            } else if !expression.starts_with("descendant-or-self::") {
                format!("self::{expression}")
            } else {
                expression
            };
            expressions.push(format!("{parenthesis}{expression}"));
            if i == len {
                return expressions.join(" | ");
            }
            i += b[i + 1..].iter().take_while(|&&c| ws(c)).count();
            start = i + 1;
            i += 1;
        }
        xpath.to_string() // The XPath expression is invalid
    }

}

/// parseXhtml() on PHP 8.4+: Dom\HTMLDocument::createFromString($content, HTML_NO_DEFAULT_NS) and
/// copyFromHtml5ToDom() of its document element
fn parse_html(content: &str) -> Dom {
    use html5ever::tendril::TendrilSink;
    let source = html5ever::parse_document(markup5ever_rcdom::RcDom::default(), Default::default()).one(content);
    let mut dom = Dom::new();
    let root = source.document.children.borrow().iter().find(|c| matches!(c.data, markup5ever_rcdom::NodeData::Element { .. })).cloned();
    if let Some(root) = root {
        copy_from_html5_to_dom(&root, &mut dom);
    }
    dom
}

/// copyFromHtml5ToDom(): text, comments and elements (an element whose name createElement() refuses is
/// left out with its content, an attribute setAttribute() refuses is left out); the content of a
/// template is its children
fn copy_from_html5_to_dom(source: &markup5ever_rcdom::Handle, target: &mut Dom) {
    use markup5ever_rcdom::NodeData as H;
    // in document order (the arena's ids are the document order of XPath results)
    let mut stack: Vec<(markup5ever_rcdom::Handle, NodeId)> = vec![(source.clone(), DOCUMENT)];
    while let Some((source, parent)) = stack.pop() {
        let node = match &source.data {
            H::Text { contents } => target.create(NodeData::Text(contents.borrow().to_string())),
            H::Comment { contents } => target.create(NodeData::Comment(contents.to_string())),
            H::ProcessingInstruction { target: t, contents } => target.create(NodeData::Pi { target: t.to_string(), data: contents.to_string() }),
            H::Element { name, attrs, template_contents, .. } => {
                let tag_name = qualified_name(name);
                if !is_xml_name(&tag_name) {
                    continue;
                }
                let mut attributes: Vec<(String, String)> = vec![];
                for a in attrs.borrow().iter() {
                    let n = qualified_name(&a.name);
                    if !is_xml_name(&n) {
                        continue;
                    }
                    match attributes.iter_mut().find(|(k, _)| *k == n) {
                        Some(e) => e.1 = a.value.to_string(),
                        None => attributes.push((n, a.value.to_string())),
                    }
                }
                let element = target.create_element(&tag_name, attributes);
                // lexbor keeps the content of a template as its children
                let children = match template_contents.borrow().as_ref() {
                    Some(content) => content.children.borrow().clone(),
                    None => source.children.borrow().clone(),
                };
                for child in children.iter().rev() {
                    stack.push((child.clone(), element));
                }
                element
            }
            _ => continue,
        };
        target.append(parent, node);
    }
}

/// the tagName / name of an element or attribute: the prefix and local name
fn qualified_name(name: &html5ever::QualName) -> String {
    match &name.prefix {
        Some(p) => format!("{}:{}", p, name.local),
        None => name.local.to_string(),
    }
}

/// xmlValidateName(): a letter, `_` or `:` and then letters, digits, `.`, `-`, `_`, `:`
fn is_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() || c == '_' || c == ':' => {}
        _ => return false,
    }
    chars.all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '\u{B7}') || ('\u{300}'..='\u{36F}').contains(&c))
}

/// $node->previousSibling
fn previous_sibling(dom: &Dom, id: NodeId) -> Option<NodeId> {
    let parent = dom.parent(id)?;
    let siblings = &dom.nodes[parent].children;
    let pos = siblings.iter().position(|&c| c == id)?;
    pos.checked_sub(1).map(|p| siblings[p])
}

/// get_debug_type() of a node that is not a DOMElement
fn debug_type(dom: &Dom, node: XNode) -> &'static str {
    match node {
        XNode::Root => "DOMDocument",
        XNode::Elem(_) => "DOMElement",
        XNode::Attr(..) => "DOMAttr",
        XNode::Text(t) => match dom.nodes[t].data {
            NodeData::Cdata(_) => "DOMCdataSection",
            NodeData::Comment(_) => "DOMComment",
            NodeData::Pi { .. } => "DOMProcessingInstruction",
            _ => "DOMText",
        },
    }
}

/// trim() with PHP's default characters
fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// libxml's escaping of a text node
fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "&#13;")
}

/// the UTF-16/UTF-32 charsets, in which convertToHtmlEntities('charset=') is not 'charset='
fn is_wide_charset(charset: &str) -> bool {
    let c = charset.to_ascii_uppercase();
    c.starts_with("UTF-16") || c.starts_with("UTF-32") || c.starts_with("UCS-2") || c.starts_with("UCS-4") || c == "UCS2" || c == "UCS4" || c == "UTF16" || c == "UTF32"
}

/// Dom\HTMLDocument::createFromString($content, …, $charset): the bytes of the content read in the
/// charset; the single-byte Latin ones (windows-1252 for all of them, as the WHATWG encoding standard
/// maps them) are decoded, any other charset reads the content as UTF-8
fn decode_charset<'a>(content: &'a str, charset: &str) -> std::borrow::Cow<'a, str> {
    const LATIN1: &[&str] = &[
        "ansi_x3.4-1968", "ascii", "cp1252", "cp819", "csisolatin1", "ibm819", "iso-8859-1", "iso-ir-100", "iso8859-1", "iso88591", "iso_8859-1",
        "iso_8859-1:1987", "l1", "latin1", "us-ascii", "windows-1252", "x-cp1252",
    ];
    if !LATIN1.contains(&charset.to_ascii_lowercase().as_str()) || content.is_ascii() {
        return content.into();
    }
    // windows-1252: 0x80–0x9F are the C1 replacements, the rest is Latin-1
    const C1: [u32; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019,
        0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    content
        .bytes()
        .map(|b| match b {
            0x80..=0x9F => char::from_u32(C1[(b - 0x80) as usize]).unwrap(),
            b => b as char,
        })
        .collect::<String>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!DOCTYPE html><html><head><title>t</title></head><body>
<form id="Form_Login" action="/Security/login/default/LoginForm" method="post">
<input type="hidden" name="SecurityID" id="Form_Login_SecurityID" value="abc">
<input type="text" name="Email" value="">
<input type="password" name="Password">
<input type="checkbox" name="Remember" value="1">
<input type="checkbox" name="Agree" checked>
<input type="radio" name="R" value="a"><input type="radio" name="R" value="b" checked><input type="radio" name="R" value="c" disabled>
<select name="S"><option value="1" disabled>One</option><option>  Two  </option></select>
<select name="M[]" multiple><option value="x" selected>X</option><option value="y" selected disabled>Y</option><option value="z">Z</option></select>
<textarea name="T[a]">Hello
 there</textarea>
<input type="text" name="T[]" value="t0"><input type="text" name="T[]" value="t1">
<fieldset disabled><input type="text" name="Off" value="no"></fieldset>
<input type="file" name="F">
<template><input name="InTemplate" value="1"></template>
<button type="submit" name="action_doLogin" value="Log in">Log in</button>
<input type="submit" name="action_other" value="Other">
</form>
<input form="Form_Login" name="Outside" value="o">
<form action="search" method="get"><input name="q" value="a b"><input type="image" name="go"></form>
</body></html>"#;

    /// the values of symfony/dom-crawler 7.4 (PHP 8.5) for the same page
    #[test]
    fn form_values() {
        let c = Crawler::new(Some(PAGE), Some("http://localhost/Security/login?BackURL=%2Fadmin"), None).unwrap();
        let form_crawler = c.filter_xpath("//form[@id='Form_Login']");
        assert_eq!(form_crawler.count(), 1);
        let mut form = form_crawler.form(None, None).unwrap();
        assert_eq!(form.get_method(), "POST");
        assert_eq!(form.get_uri().unwrap(), "http://localhost/Security/login/default/LoginForm");
        let names: Vec<String> = form.all().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["SecurityID", "Email", "Password", "Remember", "Agree", "R", "S", "M", "T[a]", "T[0]", "T[1]", "Off", "F", "Outside"]);
        assert_eq!(
            form.get_php_values(),
            [
                ("SecurityID", "abc"),
                ("Email", ""),
                ("Password", ""),
                ("Agree", "on"),
                ("R", "b"),
                ("S", "Two"),
                ("M[0]", "x"),
                ("T[a]", "Hello\n there"),
                ("T[0]", "t0"),
                ("T[1]", "t1"),
                ("Outside", "o")
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        assert!(form.has("Email") && !form.has("InTemplate") && !form.has("action_doLogin"));
        form.get_field_mut("Email").unwrap().set_value("me@example.com".into()).unwrap();
        form.get_field_mut("Remember").unwrap().tick().unwrap();
        assert_eq!(form.get_field_mut("R").unwrap().set_value("x".into()).unwrap_err(), "Input \"R\" cannot take \"x\" as a value (possible values: \"a\", \"b\", \"c\").");
        form.get_field_mut("R").unwrap().set_value("c".into()).unwrap();
        let v = form.get_php_values();
        assert!(v.contains(&("Email".into(), "me@example.com".into())) && v.contains(&("Remember".into(), "1".into())));
        // the checked radio is disabled now
        assert!(!v.iter().any(|(k, _)| k == "R"));
        let btn = form_crawler.children(None).unwrap().filter_xpath("//button[@name='action_doLogin'] | //input[@name='action_doLogin'][@type='button' or @type='submit']");
        assert_eq!(btn.count(), 1);
        assert_eq!(c.filter_xpath("//input[@id='Form_Login_SecurityID']").attr("value", None).unwrap().as_deref(), Some("abc"));

        let get_crawler = c.filter_xpath("//form[@action='search']");
        let get = get_crawler.form(None, None).unwrap();
        assert_eq!(get.get_uri().unwrap(), "http://localhost/Security/search?q=a+b");
        let img_crawler = c.filter_xpath("//input[@name='go']");
        let img = img_crawler.form(None, None).unwrap();
        assert_eq!(img.get_php_values(), [("go.x", "0"), ("go.y", "0"), ("q", "a b")].map(|(a, b)| (a.to_string(), b.to_string())));
    }

    #[test]
    fn relativize() {
        assert_eq!(Crawler::relativize("//form[@id='x']"), "descendant-or-self::form[@id='x']");
        assert_eq!(Crawler::relativize("//button[@name='a'] | //input[@name='a'][@type='button' or @type='submit']"), "descendant-or-self::button[@name='a'] | descendant-or-self::input[@name='a'][@type='button' or @type='submit']");
        assert_eq!(Crawler::relativize("/html"), "a[name() = \"b\"]");
        assert_eq!(Crawler::relativize("div"), "self::div");
        assert_eq!(Crawler::relativize("(//a | //b)"), "(descendant-or-self::a | descendant-or-self::b)");
    }
}
