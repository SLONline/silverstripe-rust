//! Minimal arena DOM with the parts of PHP's DOMDocument that the HTML5 tree builder,
//! HTMLValue and ShortcodeParser use.

/// The index of a node in [`Dom::nodes`].
pub type NodeId = usize;

/// The kind and the data of a node.
#[derive(Clone, Debug)]
pub enum NodeData {
    /// The document (always node [`DOCUMENT`]).
    Document,
    /// DOMDocumentType (DOMImplementation::createDocumentType('html'))
    DocumentType {
        /// The doctype name (`html`).
        name: String,
    },
    /// DOMDocumentFragment
    DocumentFragment,
    /// DOMElement
    Element {
        /// The qualified tag name.
        name: String,
        /// The attributes (qualified name, value), in document order.
        attrs: Vec<(String, String)>,
        /// The namespaceURI.
        ns: Option<String>,
        /// The namespace declarations libxml keeps on the node (prefix, URI; prefix `None` is the default
        /// namespace).
        ns_defs: Vec<(Option<String>, String)>,
    },
    /// A text node.
    Text(String),
    /// A comment.
    Comment(String),
    /// A CDATA section.
    Cdata(String),
    /// A processing instruction.
    Pi {
        /// The target (the name after `<?`).
        target: String,
        /// The data.
        data: String,
    },
}

/// A node of the arena.
#[derive(Clone, Debug)]
pub struct Node {
    /// The kind and the data of the node.
    pub data: NodeData,
    /// The parent node (`None` for the document and for detached nodes).
    pub parent: Option<NodeId>,
    /// The child nodes in order.
    pub children: Vec<NodeId>,
}

/// A document: an arena of nodes, the document node being [`DOCUMENT`].
#[derive(Clone, Debug)]
pub struct Dom {
    /// The nodes by [`NodeId`].
    pub nodes: Vec<Node>,
}

/// The id of the document node.
pub const DOCUMENT: NodeId = 0;

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

impl Dom {
    /// An empty document.
    pub fn new() -> Self {
        Dom { nodes: vec![Node { data: NodeData::Document, parent: None, children: vec![] }] }
    }

    /// Adds a detached node and returns its id.
    pub fn create(&mut self, data: NodeData) -> NodeId {
        self.nodes.push(Node { data, parent: None, children: vec![] });
        self.nodes.len() - 1
    }

    /// Adds a detached element without a namespace.
    pub fn create_element(&mut self, name: &str, attrs: Vec<(String, String)>) -> NodeId {
        self.create(NodeData::Element { name: name.to_string(), attrs, ns: None, ns_defs: vec![] })
    }

    /// DOMElement::$namespaceURI
    pub fn namespace_uri(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].data {
            NodeData::Element { ns, .. } => ns.as_deref(),
            _ => None,
        }
    }

    /// DOMElement::$localName (the part after the prefix of a namespaced element)
    pub fn local_name(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].data {
            NodeData::Element { name, ns: Some(_), .. } => Some(name.split_once(':').map_or(name.as_str(), |(_, l)| l)),
            NodeData::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    /// DOMNode::hasChildNodes()
    pub fn has_child_nodes(&self, id: NodeId) -> bool {
        !self.nodes[id].children.is_empty()
    }

    /// DOMDocument::$documentElement
    pub fn document_element(&self) -> Option<NodeId> {
        self.nodes[DOCUMENT].children.iter().copied().find(|&c| self.is_element(c))
    }

    /// Namespaces in scope of `id` as (prefix, href), nearest declaration first
    /// (libxml xmlGetNsList()).
    pub fn ns_in_scope(&self, id: NodeId) -> Vec<(Option<String>, String)> {
        let mut out: Vec<(Option<String>, String)> = vec![];
        let mut cur = Some(id);
        while let Some(n) = cur {
            if let NodeData::Element { ns_defs, .. } = &self.nodes[n].data {
                for (p, h) in ns_defs {
                    if !out.iter().any(|(q, _)| q == p) {
                        out.push((p.clone(), h.clone()));
                    }
                }
            }
            cur = self.nodes[n].parent;
        }
        out
    }

    /// The tag name of an element (`None` for other nodes).
    pub fn tag_name(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].data {
            NodeData::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Whether the node is an element.
    pub fn is_element(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].data, NodeData::Element { .. })
    }

    /// The parent of the node.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    /// DOMElement::getAttribute(): the value of the attribute, if the element has it.
    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match &self.nodes[id].data {
            NodeData::Element { attrs, .. } => attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    /// DOMElement::setAttribute – replaces in place or appends
    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        if let NodeData::Element { attrs, .. } = &mut self.nodes[id].data {
            match attrs.iter_mut().find(|(k, _)| k == name) {
                Some(a) => a.1 = value.to_string(),
                None => attrs.push((name.to_string(), value.to_string())),
            }
        }
    }

    /// Detaches the node from its parent (DOMNode::removeChild() on its parent).
    pub fn detach(&mut self, id: NodeId) {
        if let Some(p) = self.nodes[id].parent.take() {
            self.nodes[p].children.retain(|&c| c != id);
        }
    }

    /// DOMNode::appendChild (moves the node when it is already attached)
    pub fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    /// DOMNode::insertBefore
    pub fn insert_before(&mut self, parent: NodeId, child: NodeId, reference: NodeId) {
        self.detach(child);
        let pos = self.nodes[parent].children.iter().position(|&c| c == reference);
        self.nodes[child].parent = Some(parent);
        match pos {
            Some(i) => self.nodes[parent].children.insert(i, child),
            None => self.nodes[parent].children.push(child),
        }
    }

    /// DOMNode::$nextSibling.
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let p = self.nodes[id].parent?;
        let ch = &self.nodes[p].children;
        let i = ch.iter().position(|&c| c == id)?;
        ch.get(i + 1).copied()
    }

    /// Document::importNode(node, deep=true)
    pub fn import(&mut self, other: &Dom, id: NodeId) -> NodeId {
        let new = self.create(other.nodes[id].data.clone());
        for &c in &other.nodes[id].children {
            let nc = self.import(other, c);
            self.nodes[nc].parent = Some(new);
            self.nodes[new].children.push(nc);
        }
        new
    }

    /// Descendants of `root` in document order (excluding root)
    pub fn descendants(&self, root: NodeId) -> Vec<NodeId> {
        let mut out = vec![];
        let mut stack: Vec<NodeId> = self.nodes[root].children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(self.nodes[n].children.iter().rev().copied());
        }
        out
    }

    /// First element with the given name in document order
    pub fn find_element(&self, name: &str) -> Option<NodeId> {
        self.descendants(DOCUMENT).into_iter().find(|&n| self.tag_name(n) == Some(name))
    }
}
