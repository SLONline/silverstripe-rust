//! `Masterminds\HTML5\Serializer\OutputRules`: the HTML5 serializer behind HTML5::saveHTML().

use super::rules_interface::RulesInterface;
use super::traverser::Traverser;
use crate::dom::{Dom, NodeData, NodeId};
use crate::html5::Options;
use crate::html5::elements::{self as el, TEXT_RAW, VOID_TAG};

/// `OutputRules::NAMESPACE_HTML`.
pub const NAMESPACE_HTML: &str = "http://www.w3.org/1999/xhtml";
/// `OutputRules::NAMESPACE_MATHML`.
pub const NAMESPACE_MATHML: &str = "http://www.w3.org/1998/Math/MathML";
/// `OutputRules::NAMESPACE_SVG`.
pub const NAMESPACE_SVG: &str = "http://www.w3.org/2000/svg";
/// `OutputRules::NAMESPACE_XLINK`.
pub const NAMESPACE_XLINK: &str = "http://www.w3.org/1999/xlink";
/// `OutputRules::NAMESPACE_XML`.
pub const NAMESPACE_XML: &str = "http://www.w3.org/XML/1998/namespace";
/// `OutputRules::NAMESPACE_XMLNS`.
pub const NAMESPACE_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

const IMPLICIT_NAMESPACES: &[&str] = &[NAMESPACE_HTML, NAMESPACE_SVG, NAMESPACE_MATHML, NAMESPACE_XML, NAMESPACE_XMLNS];

/// `OutputRules::IM_IN_HTML`.
pub const IM_IN_HTML: u32 = 1;
/// `OutputRules::IM_IN_SVG`.
pub const IM_IN_SVG: u32 = 2;
/// `OutputRules::IM_IN_MATHML`.
pub const IM_IN_MATHML: u32 = 3;

/// `OutputRules::DOCTYPE`.
pub const DOCTYPE: &str = "<!DOCTYPE html>";

/// One entry of OutputRules::$nonBooleanAttributes: an attribute that keeps `=""` when empty.
/// `local_name_prefix` stands for the xpath rule `starts-with(local-name(), '…')`.
#[derive(Clone, Debug, Default)]
pub struct NonBooleanRule {
    /// The namespace URI of the element.
    pub node_namespace: Option<String>,
    /// The namespace URI of the attribute.
    pub attr_namespace: Option<String>,
    /// The element names.
    pub node_name: Option<Vec<String>>,
    /// The attribute names.
    pub attr_name: Option<Vec<String>>,
    /// The attribute local name prefix.
    pub local_name_prefix: Option<String>,
}

const NON_BOOLEAN_HTML_ATTRS: &[&str] = &[
    "href", "hreflang", "http-equiv", "icon", "id", "keytype", "kind", "label", "lang", "language", "list", "maxlength",
    "media", "method", "name", "placeholder", "rel", "rows", "rowspan", "sandbox", "spellcheck", "scope", "seamless",
    "shape", "size", "sizes", "span", "src", "srcdoc", "srclang", "srcset", "start", "step", "style", "summary",
    "tabindex", "target", "title", "type", "value", "width", "border", "charset", "cite", "class", "code", "codebase",
    "color", "cols", "colspan", "content", "coords", "data", "datetime", "default", "dir", "dirname", "enctype", "for",
    "form", "formaction", "headers", "height", "accept", "accept-charset", "accesskey", "action", "align", "alt",
    "bgcolor",
];

/// `Masterminds\HTML5\Serializer\OutputRules`.
pub struct OutputRules {
    encode: bool,
    out: String,
    output_mode: u32,
    non_boolean_attributes: Vec<NonBooleanRule>,
}

impl OutputRules {
    /// OutputRules::__construct($output, $options)
    pub fn new(options: &Options) -> Self {
        OutputRules {
            encode: options.encode_entities,
            out: String::new(),
            output_mode: IM_IN_HTML,
            non_boolean_attributes: vec![
                NonBooleanRule {
                    node_namespace: Some(NAMESPACE_HTML.into()),
                    attr_name: Some(NON_BOOLEAN_HTML_ATTRS.iter().map(|s| s.to_string()).collect()),
                    ..Default::default()
                },
                NonBooleanRule {
                    node_namespace: Some(NAMESPACE_HTML.into()),
                    local_name_prefix: Some("data-".into()),
                    ..Default::default()
                },
            ],
        }
    }

    /// OutputRules::addRule().
    pub fn add_rule(&mut self, rule: NonBooleanRule) {
        self.non_boolean_attributes.push(rule);
    }

    /// The serialized output (the stream PHP writes to)
    pub fn into_output(self) -> String {
        self.out
    }

    fn doctype(&mut self) {
        self.wr(DOCTYPE);
        self.nl();
    }

    /// OutputRules::namespaceAttrs(): xmlns declarations new on this element (by value) that
    /// are not implicit (XPath `namespace::*[not(.=../../namespace::*)]`)
    fn namespace_attrs(&mut self, dom: &Dom, ele: NodeId) {
        let parent_values: Vec<String> = match dom.parent(ele) {
            Some(p) if dom.is_element(p) => {
                let mut v: Vec<String> = dom.ns_in_scope(p).into_iter().map(|(_, h)| h).collect();
                v.push(NAMESPACE_XML.into());
                v
            }
            _ => vec![],
        };
        let mut nodes: Vec<(Option<String>, String)> = dom.ns_in_scope(ele);
        nodes.reverse();
        for (prefix, href) in nodes {
            if parent_values.contains(&href) || IMPLICIT_NAMESPACES.contains(&href.as_str()) {
                continue;
            }
            let name = match prefix {
                Some(p) => format!("xmlns:{p}"),
                None => "xmlns".to_string(),
            };
            let v = self.enc(&href, true);
            self.wr(" ");
            self.wr(&name);
            self.wr("=\"");
            self.wr(&v);
            self.wr("\"");
        }
    }

    fn tag_name<'d>(&self, t: &Traverser, dom: &'d Dom, ele: NodeId) -> &'d str {
        if t.is_local_element(ele) { dom.local_name(ele).unwrap_or("") } else { dom.tag_name(ele).unwrap_or("") }
    }

    fn open_tag(&mut self, t: &Traverser, dom: &Dom, ele: NodeId) {
        let name = self.tag_name(t, dom, ele).to_string();
        self.wr("<");
        self.wr(&name);
        self.attrs(dom, ele);
        self.namespace_attrs(dom, ele);
        if self.output_mode == IM_IN_HTML {
            self.wr(">");
        } else if dom.has_child_nodes(ele) {
            self.wr(">");
        } else {
            self.wr(" />");
        }
    }

    fn attrs(&mut self, dom: &Dom, ele: NodeId) {
        let NodeData::Element { attrs, .. } = &dom.nodes[ele].data else { return };
        for (name, value) in attrs {
            let val = self.enc(value, true);
            let attr_name = dom_attr_name(dom, ele, name);
            let name = if self.output_mode == IM_IN_SVG {
                el::normalize_svg_attribute(name)
            } else if self.output_mode == IM_IN_MATHML {
                el::normalize_mathml_attribute(name)
            } else {
                name.clone()
            };
            self.wr(" ");
            self.wr(&name);
            if !val.is_empty() || self.non_boolean_attribute(dom, ele, &attr_name) {
                self.wr("=\"");
                self.wr(&val);
                self.wr("\"");
            }
        }
    }

    fn non_boolean_attribute(&self, dom: &Dom, ele: NodeId, attr: &(Option<String>, String)) -> bool {
        let (attr_ns, attr_local) = attr;
        let ele_ns = dom.namespace_uri(ele);
        let ele_local = dom.local_name(ele).unwrap_or("");
        for rule in &self.non_boolean_attributes {
            if rule.node_namespace.as_deref().is_some_and(|n| Some(n) != ele_ns) {
                continue;
            }
            if rule.attr_namespace.as_deref().is_some_and(|n| Some(n) != attr_ns.as_deref()) {
                continue;
            }
            if rule.node_name.as_ref().is_some_and(|n| !n.iter().any(|x| x == ele_local)) {
                continue;
            }
            if rule.attr_name.as_ref().is_some_and(|n| !n.iter().any(|x| x == attr_local)) {
                continue;
            }
            if rule.local_name_prefix.as_ref().is_some_and(|p| !attr_local.starts_with(p.as_str())) {
                continue;
            }
            return true;
        }
        false
    }

    fn close_tag(&mut self, t: &Traverser, dom: &Dom, ele: NodeId) {
        if self.output_mode == IM_IN_HTML || dom.has_child_nodes(ele) {
            let name = self.tag_name(t, dom, ele).to_string();
            self.wr("</");
            self.wr(&name);
            self.wr(">");
        }
    }

    fn wr(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn nl(&mut self) {
        self.out.push('\n');
    }

    fn enc(&self, text: &str, attribute: bool) -> String {
        if !self.encode {
            return self.escape(text, attribute);
        }
        crate::php::htmlentities_html5(text)
    }

    fn escape(&self, text: &str, attribute: bool) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '"' if attribute => out.push_str("&quot;"),
                '<' if !attribute => out.push_str("&lt;"),
                '>' if !attribute => out.push_str("&gt;"),
                '&' => out.push_str("&amp;"),
                '\u{a0}' => out.push_str("&nbsp;"),
                c => out.push(c),
            }
        }
        out
    }
}

/// The namespace URI and local name of an attribute (a prefixed attribute is namespaced when
/// its prefix is declared in scope)
fn dom_attr_name(dom: &Dom, ele: NodeId, name: &str) -> (Option<String>, String) {
    if let Some((prefix, local)) = name.split_once(':').filter(|(p, _)| !p.is_empty()) {
        if prefix == "xml" {
            return (Some(NAMESPACE_XML.into()), local.into());
        }
        if let Some((_, href)) = dom.ns_in_scope(ele).into_iter().find(|(p, _)| p.as_deref() == Some(prefix)) {
            return (Some(href), local.into());
        }
    }
    (None, name.to_string())
}

impl RulesInterface for OutputRules {
    fn document(&mut self, t: &Traverser, dom: &Dom, node: NodeId) {
        self.doctype();
        if dom.document_element().is_some() {
            for &n in &dom.nodes[node].children {
                t.node(self, n);
            }
            self.nl();
        }
    }

    fn element(&mut self, t: &Traverser, dom: &Dom, ele: NodeId) {
        let mut name = self.tag_name(t, dom, ele).to_string();
        if name == "svg" {
            self.output_mode = IM_IN_SVG;
            name = el::normalize_svg_element(&name);
        } else if name == "math" {
            self.output_mode = IM_IN_MATHML;
        }
        self.open_tag(t, dom, ele);
        let handled_as_void_tag = self.output_mode != IM_IN_HTML && !dom.has_child_nodes(ele);
        if el::is_a(&name, TEXT_RAW) {
            for &child in &dom.nodes[ele].children {
                match &dom.nodes[child].data {
                    NodeData::Text(d) | NodeData::Cdata(d) | NodeData::Comment(d) => self.wr(d),
                    NodeData::Element { .. } => self.element(t, dom, child),
                    _ => {}
                }
            }
        } else {
            if dom.has_child_nodes(ele) {
                t.children(self, &dom.nodes[ele].children);
            }
            if name == "svg" || name == "math" {
                self.output_mode = IM_IN_HTML;
            }
        }
        if !handled_as_void_tag && !el::is_a(&name, VOID_TAG) {
            self.close_tag(t, dom, ele);
        }
    }

    fn text(&mut self, _t: &Traverser, dom: &Dom, ele: NodeId) {
        let NodeData::Text(data) = &dom.nodes[ele].data else { return };
        if let Some(p) = dom.parent(ele).filter(|&p| dom.is_element(p)) {
            if el::is_a(dom.local_name(p).unwrap_or(""), TEXT_RAW) {
                self.wr(data);
                return;
            }
        }
        let v = self.enc(data, false);
        self.wr(&v);
    }

    /// DOMDocument::saveXML($cdata)
    fn cdata(&mut self, _t: &Traverser, dom: &Dom, ele: NodeId) {
        if let NodeData::Cdata(d) = &dom.nodes[ele].data {
            self.wr("<![CDATA[");
            self.wr(d);
            self.wr("]]>");
        }
    }

    /// DOMDocument::saveXML($comment)
    fn comment(&mut self, _t: &Traverser, dom: &Dom, ele: NodeId) {
        if let NodeData::Comment(d) = &dom.nodes[ele].data {
            self.wr("<!--");
            self.wr(d);
            self.wr("-->");
        }
    }

    fn processor_instruction(&mut self, _t: &Traverser, dom: &Dom, ele: NodeId) {
        if let NodeData::Pi { target, data } = &dom.nodes[ele].data {
            self.wr("<?");
            self.wr(target);
            self.wr(" ");
            self.wr(data);
            self.wr("?>");
        }
    }
}
