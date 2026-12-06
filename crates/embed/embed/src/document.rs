//! `Embed\Document` – the HTML of the response as a DOM, and the XPath selections the detectors
//! make (`.//tag` with lowercase attribute matches, `.//head/title`). The HTML is parsed by the
//! masterminds HTML5 tree builder instead of libxml; the body is read as UTF-8.

use html5::dom::{Dom, NodeData, NodeId, DOCUMENT};

use crate::query_result::QueryResult;

/// `Embed\Document`: the parsed HTML of a response.
pub struct Document {
    dom: Dom,
}

impl Document {
    /// __construct(): `<br>` gets a newline before it, then the HTML is parsed
    pub fn new(html: &str) -> Document {
        let html = html.replace("<br>", "\n<br>").replace("<br ", "\n<br ");
        let dom = if html.is_empty() { Dom::new() } else { html5::parse(&html) };
        Document { dom }
    }

    /// The parsed DOM.
    pub fn dom(&self) -> &Dom {
        &self.dom
    }

    /// `select('.//<tag>', $attributes)`: the elements, each attribute compared lowercase
    /// (`php:functionString("strtolower", @name)="value"`)
    pub fn select(&self, tag: &str, attributes: &[(&str, &str)]) -> QueryResult<'_> {
        let nodes = self
            .dom
            .descendants(DOCUMENT)
            .into_iter()
            .filter(|&n| self.dom.tag_name(n).is_some_and(|t| t.eq_ignore_ascii_case(tag)))
            .filter(|&n| attributes.iter().all(|(name, value)| self.dom.attr(n, name).is_some_and(|a| a.to_lowercase() == value.to_lowercase())))
            .collect();
        QueryResult::new(self, nodes)
    }

    /// select('.//head/title'): titles in the head (libxml puts a title outside the body there)
    pub fn select_head_title(&self) -> QueryResult<'_> {
        let nodes = self
            .dom
            .descendants(DOCUMENT)
            .into_iter()
            .filter(|&n| self.dom.tag_name(n).is_some_and(|t| t.eq_ignore_ascii_case("title")))
            .filter(|&n| match self.dom.parent(n) {
                None => true,
                Some(p) => p == DOCUMENT || self.dom.tag_name(p).is_some_and(|t| t.eq_ignore_ascii_case("head") || t.eq_ignore_ascii_case("html")),
            })
            .collect();
        QueryResult::new(self, nodes)
    }

    /// link($rel, $extra): the href of the first matching `<link>`
    pub fn link_href(&self, rel: &str, extra: &[(&str, &str)]) -> Option<String> {
        let mut attrs = vec![("rel", rel)];
        attrs.extend_from_slice(extra);
        self.select("link", &attrs).get(Some("href"))
    }

    /// DOMNode::$nodeValue: the text content
    pub fn node_value(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.text_into(id, &mut out);
        out
    }

    fn text_into(&self, id: NodeId, out: &mut String) {
        match &self.dom.nodes[id].data {
            NodeData::Text(t) | NodeData::Cdata(t) => out.push_str(t),
            NodeData::Comment(_) | NodeData::Pi { .. } => {}
            _ => {
                for &c in &self.dom.nodes[id].children {
                    if !matches!(self.dom.nodes[c].data, NodeData::Comment(_) | NodeData::Pi { .. }) {
                        self.text_into(c, out);
                    }
                }
            }
        }
    }
}
