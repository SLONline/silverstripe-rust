//! The subset of the libxml2 2.10.3 tree (tree.c) that the HTML parser builds and that
//! HTMLPurifier_Lexer_DOMLex reads through PHP's DOM extension.

pub(crate) type NodeId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeType {
    Element,
    Text,
    CDataSection,
    Comment,
    Pi,
    DocumentType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// Not linked anywhere.
    None,
    /// A child of the document node.
    Document,
    Node(NodeId),
}

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) node_type: NodeType,
    /// Element name, PI target or DTD name.
    pub(crate) name: Option<String>,
    /// Text, CDATA, comment or PI data.
    pub(crate) content: Option<String>,
    /// Attributes of an element: name and value (None: an attribute without children).
    pub(crate) attributes: Vec<(String, Option<String>)>,
    pub(crate) parent: Parent,
    pub(crate) children: Vec<NodeId>,
    /// DTD ExternalID and SystemID.
    pub(crate) external_id: Option<String>,
    pub(crate) system_id: Option<String>,
}

impl Node {
    fn new(node_type: NodeType, name: Option<String>, content: Option<String>) -> Self {
        Node {
            node_type,
            name,
            content,
            attributes: Vec::new(),
            parent: Parent::None,
            children: Vec::new(),
            external_id: None,
            system_id: None,
        }
    }
}

/// An HTML document (htmlDocPtr).
#[derive(Debug, Clone, Default)]
pub(crate) struct Document {
    pub(crate) nodes: Vec<Node>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) int_subset: Option<NodeId>,
}

impl Document {
    pub(crate) fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    fn alloc(&mut self, node: Node) -> NodeId {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// xmlNewDocNodeEatName
    pub(crate) fn new_element(&mut self, name: String) -> NodeId {
        self.alloc(Node::new(NodeType::Element, Some(name), None))
    }

    /// xmlNewText / xmlSAX2TextNode
    pub(crate) fn new_text(&mut self, content: String) -> NodeId {
        self.alloc(Node::new(NodeType::Text, None, Some(content)))
    }

    /// xmlNewCDataBlock
    pub(crate) fn new_cdata_block(&mut self, content: String) -> NodeId {
        self.alloc(Node::new(NodeType::CDataSection, None, Some(content)))
    }

    /// xmlNewDocComment
    pub(crate) fn new_comment(&mut self, content: String) -> NodeId {
        self.alloc(Node::new(NodeType::Comment, None, Some(content)))
    }

    /// xmlNewDocPI
    pub(crate) fn new_pi(&mut self, target: String, data: Option<String>) -> NodeId {
        self.alloc(Node::new(NodeType::Pi, Some(target), data))
    }

    /// xmlNewNsPropEatName (no namespace in HTML)
    pub(crate) fn new_prop(&mut self, node: NodeId, name: String, value: Option<String>) {
        self.nodes[node].attributes.push((name, value));
    }

    pub(crate) fn content_mut(&mut self, id: NodeId) -> &mut String {
        self.nodes[id].content.get_or_insert_with(String::new)
    }

    pub(crate) fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].children.last().copied()
    }

    fn siblings(&self, parent: Parent) -> &Vec<NodeId> {
        match parent {
            Parent::Node(p) => &self.nodes[p].children,
            _ => &self.children,
        }
    }

    fn siblings_mut(&mut self, parent: Parent) -> &mut Vec<NodeId> {
        match parent {
            Parent::Node(p) => &mut self.nodes[p].children,
            _ => &mut self.children,
        }
    }

    /// The previous sibling of a linked node.
    pub(crate) fn prev_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent;
        if parent == Parent::None {
            return None;
        }
        let list = self.siblings(parent);
        let pos = list.iter().position(|&n| n == id)?;
        if pos == 0 { None } else { Some(list[pos - 1]) }
    }

    /// The next sibling of a linked node (DOMNode::$nextSibling).
    pub(crate) fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.nodes[id].parent;
        if parent == Parent::None {
            return None;
        }
        let list = self.siblings(parent);
        let pos = list.iter().position(|&n| n == id)?;
        list.get(pos + 1).copied()
    }

    /// xmlAddChild(parent, cur): a text node is merged into a trailing text node.
    pub(crate) fn add_child(&mut self, parent: Parent, cur: NodeId) -> NodeId {
        if self.nodes[cur].node_type == NodeType::Text {
            let last = self.siblings(parent).last().copied();
            if let Some(last) = last {
                if self.nodes[last].node_type == NodeType::Text {
                    let add = self.nodes[cur].content.clone().unwrap_or_default();
                    self.content_mut(last).push_str(&add);
                    return last;
                }
            }
        }
        self.nodes[cur].parent = parent;
        self.siblings_mut(parent).push(cur);
        cur
    }

    /// xmlAddSibling(cur, elem): elem goes after the last sibling of cur.
    pub(crate) fn add_sibling(&mut self, cur: NodeId, elem: NodeId) -> NodeId {
        let parent = self.nodes[cur].parent;
        let last = self.siblings(parent).last().copied().unwrap_or(cur);
        if self.nodes[last].node_type == NodeType::Text && self.nodes[elem].node_type == NodeType::Text {
            let add = self.nodes[elem].content.clone().unwrap_or_default();
            self.content_mut(last).push_str(&add);
            return last;
        }
        self.nodes[elem].parent = parent;
        self.siblings_mut(parent).push(elem);
        elem
    }

    /// xmlUnlinkNode
    pub(crate) fn unlink(&mut self, id: NodeId) {
        let parent = self.nodes[id].parent;
        if parent == Parent::None {
            return;
        }
        self.siblings_mut(parent).retain(|&n| n != id);
        self.nodes[id].parent = Parent::None;
        if self.int_subset == Some(id) {
            self.int_subset = None;
        }
    }

    /// DOMNode::removeChild
    pub(crate) fn remove_child(&mut self, parent: NodeId, child: NodeId) {
        if self.nodes[child].parent == Parent::Node(parent) {
            self.unlink(child);
        }
    }

    /// xmlGetIntSubset
    pub(crate) fn get_int_subset(&self) -> Option<NodeId> {
        if self.int_subset.is_some() {
            return self.int_subset;
        }
        self.children.iter().copied().find(|&c| self.nodes[c].node_type == NodeType::DocumentType)
    }

    /// xmlCreateIntSubset on an HTML document: the DTD becomes the first child.
    pub(crate) fn create_int_subset(
        &mut self,
        name: Option<String>,
        external_id: Option<String>,
        system_id: Option<String>,
    ) -> Option<NodeId> {
        if self.int_subset.is_some() {
            return None;
        }
        let mut dtd = Node::new(NodeType::DocumentType, name, None);
        dtd.external_id = external_id;
        dtd.system_id = system_id;
        dtd.parent = Parent::Document;
        let id = self.alloc(dtd);
        self.int_subset = Some(id);
        self.children.insert(0, id);
        Some(id)
    }

    /// DOMElement::getElementsByTagName($name)->item(0): the first descendant element in
    /// document order whose name is `name`.
    pub(crate) fn first_element_by_tag_name(&self, root: Parent, name: &str) -> Option<NodeId> {
        let mut stack: Vec<NodeId> = self.siblings(root).iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let node = &self.nodes[id];
            if node.node_type == NodeType::Element && node.name.as_deref() == Some(name) {
                return Some(id);
            }
            stack.extend(node.children.iter().rev().copied());
        }
        None
    }
}
