//! `Masterminds\HTML5\Serializer\Traverser`: walks a DOM and hands each node to the rules.

use super::rules_interface::RulesInterface;
use crate::dom::{Dom, NodeData, NodeId};
use crate::html5::Options;

const LOCAL_NS: &[(&str, &str)] =
    &[("http://www.w3.org/1999/xhtml", "html"), ("http://www.w3.org/1998/Math/MathML", "math"), ("http://www.w3.org/2000/svg", "svg")];

/// `Masterminds\HTML5\Serializer\Traverser`.
pub struct Traverser<'a> {
    dom: &'a Dom,
    root: NodeId,
    /// The serializer options.
    pub options: Options,
}

impl<'a> Traverser<'a> {
    /// Traverser::__construct($dom, $out, $rules, $options); `root` is the document,
    /// fragment or node to serialize.
    pub fn new(dom: &'a Dom, root: NodeId, options: &Options) -> Self {
        Traverser { dom, root, options: options.clone() }
    }

    /// Traverser::walk()
    pub fn walk(&self, rules: &mut dyn RulesInterface) {
        match self.dom.nodes[self.root].data {
            NodeData::Document => rules.document(self, self.dom, self.root),
            NodeData::DocumentFragment => {
                if self.dom.has_child_nodes(self.root) {
                    self.children(rules, &self.dom.nodes[self.root].children);
                }
            }
            _ => self.node(rules, self.root),
        }
    }

    /// Traverser::node()
    pub fn node(&self, rules: &mut dyn RulesInterface, node: NodeId) {
        match self.dom.nodes[node].data {
            NodeData::Element { .. } => rules.element(self, self.dom, node),
            NodeData::Text(_) => rules.text(self, self.dom, node),
            NodeData::Cdata(_) => rules.cdata(self, self.dom, node),
            NodeData::Pi { .. } => rules.processor_instruction(self, self.dom, node),
            NodeData::Comment(_) => rules.comment(self, self.dom, node),
            _ => {}
        }
    }

    /// Traverser::children()
    pub fn children(&self, rules: &mut dyn RulesInterface, nodes: &[NodeId]) {
        for &n in nodes {
            self.node(rules, n);
        }
    }

    /// Traverser::isLocalElement(): an element in the HTML, MathML or SVG namespace
    pub fn is_local_element(&self, ele: NodeId) -> bool {
        match self.dom.namespace_uri(ele) {
            Some(uri) if !uri.is_empty() => LOCAL_NS.iter().any(|(u, _)| *u == uri),
            _ => false,
        }
    }
}
