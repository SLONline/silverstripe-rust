//! MarkedSet (framework/src/ORM/Hierarchy/MarkedSet.php) – marks the nodes of a hierarchy that a
//! tree view shows: expanded up to `node_threshold_total` marked nodes, nodes with more than
//! `node_threshold_leaf` children are "limited" (shown as a link to the list view).
//!
//! The nodes are handles of type `N`; the hierarchy is read through `children` / `num_children`
//! (Hierarchy::getChildrenForTree() / numChildren()). Rendering (renderSubtree()) is left to the
//! caller, which walks the [`Subtree`] built by [`MarkedSet::get_subtree`].

use std::collections::{HashMap, HashSet};

/// The data of one node passed to the template (`getSubtree()` array)
pub struct Subtree<N> {
    /// the node
    pub node: N,
    /// the node is marked
    pub marked: bool,
    /// the node is expanded
    pub expanded: bool,
    /// the node is opened in the tree
    pub opened: bool,
    /// depth in the tree (0 for the subtree of the root)
    pub depth: usize,
    /// count of DB children (0 when limited past `node_threshold_leaf`)
    pub count: usize,
    /// the node has more than `node_threshold_leaf` children, which are not listed
    pub limited: bool,
    /// the subtrees of the marked children (empty unless expanded and not limited)
    pub children: Vec<Subtree<N>>,
}

/// `MarkedSet`: the marked, expanded and opened nodes of a hierarchy below `root`.
pub struct MarkedSet<'a, N: Clone> {
    root: N,
    id: Box<dyn Fn(&N) -> i64 + 'a>,
    children: Box<dyn Fn(&N) -> Vec<N> + 'a>,
    num_children: Box<dyn Fn(&N) -> usize + 'a>,
    /// `node_threshold_total`
    pub node_count_threshold: usize,
    /// `node_threshold_leaf`
    pub max_child_nodes: usize,
    /// `$enableLimiting`: limit nodes with more than `max_child_nodes` children
    pub enable_limiting: bool,
    /// `$markedNodes` keeps insertion order (PHP array)
    marked_order: Vec<i64>,
    marked: HashMap<i64, N>,
    expanded: HashSet<i64>,
    tree_opened: HashSet<i64>,
    /// setMarkingFilter() / setMarkingFilterFunction(): only matching children are marked
    marking_filter: Option<Box<dyn Fn(&N) -> bool + 'a>>,
}

impl<'a, N: Clone> MarkedSet<'a, N> {
    /// __construct($rootNode, …, $nodeCountThreshold, $maxChildNodes): `id`, `children` and `num_children`
    /// read the hierarchy of the handles (PHP calls the node's methods); limiting starts enabled.
    pub fn new(
        root: N,
        id: impl Fn(&N) -> i64 + 'a,
        children: impl Fn(&N) -> Vec<N> + 'a,
        num_children: impl Fn(&N) -> usize + 'a,
        node_count_threshold: usize,
        max_child_nodes: usize,
    ) -> Self {
        MarkedSet {
            root,
            id: Box::new(id),
            children: Box::new(children),
            num_children: Box::new(num_children),
            node_count_threshold,
            max_child_nodes,
            enable_limiting: true,
            marked_order: vec![],
            marked: HashMap::new(),
            expanded: HashSet::new(),
            tree_opened: HashSet::new(),
            marking_filter: None,
        }
    }

    /// setMarkingFilter($parameterName, $parameterValue): `$node->$parameterName == $value` (a list:
    /// in_array); `field` reads the parameter of a node
    pub fn set_marking_filter(&mut self, parameter_name: &str, values: Vec<crate::php_serialize::PhpValue>, field: impl Fn(&N, &str) -> crate::php_serialize::PhpValue + 'a) -> &mut Self {
        let name = parameter_name.to_string();
        self.marking_filter = Some(Box::new(move |n: &N| {
            let v = field(n, &name);
            values.iter().any(|x| v.loose_eq(x))
        }));
        self
    }

    /// setMarkingFilterFunction($callback)
    pub fn set_marking_filter_function(&mut self, callback: impl Fn(&N) -> bool + 'a) -> &mut Self {
        self.marking_filter = Some(Box::new(callback));
        self
    }

    /// markingFilterMatches()
    fn marking_filter_matches(&self, node: &N) -> bool {
        self.marking_filter.as_ref().is_none_or(|f| f(node))
    }

    fn mark(&mut self, node: &N) -> i64 {
        let id = (self.id)(node);
        if !self.marked.contains_key(&id) {
            self.marked_order.push(id);
        }
        self.marked.insert(id, node.clone());
        id
    }

    /// markExpanded($node): mark the node and expand it
    pub fn mark_expanded(&mut self, node: &N) {
        let id = self.mark(node);
        self.expanded.insert(id);
    }

    /// markUnexpanded($node): mark the node without expanding it
    pub fn mark_unexpanded(&mut self, node: &N) {
        let id = self.mark(node);
        self.expanded.remove(&id);
    }

    /// markOpened($node): mark the node and open it in the tree
    pub fn mark_opened(&mut self, node: &N) {
        let id = self.mark(node);
        self.tree_opened.insert(id);
    }

    /// markClosed($node): mark the node and close it in the tree
    pub fn mark_closed(&mut self, node: &N) {
        let id = self.mark(node);
        self.tree_opened.remove(&id);
    }

    /// isMarked($node)
    pub fn is_marked(&self, node: &N) -> bool {
        self.marked.contains_key(&(self.id)(node))
    }

    /// isExpanded($node)
    pub fn is_expanded(&self, node: &N) -> bool {
        self.expanded.contains(&(self.id)(node))
    }

    /// isTreeOpened($node)
    pub fn is_tree_opened(&self, node: &N) -> bool {
        self.tree_opened.contains(&(self.id)(node))
    }

    /// clearMarks(): unmark every node
    pub fn clear_marks(&mut self) {
        self.marked_order.clear();
        self.marked.clear();
        self.expanded.clear();
        self.tree_opened.clear();
    }

    /// markedNodeIDs()
    pub fn marked_node_ids(&self) -> Vec<i64> {
        self.marked_order.clone()
    }

    /// isNodeLimited()
    fn is_node_limited(&self, node: &N, count: Option<usize>) -> bool {
        // Singleton root node isn't limited
        if (self.id)(node) == 0 || !self.enable_limiting {
            return false;
        }
        let count = count.unwrap_or_else(|| (self.num_children)(node));
        count > self.max_child_nodes
    }

    /// markChildren()
    fn mark_children(&mut self, node: &N) -> Vec<N> {
        self.mark_expanded(node);
        // If too many children leave closed
        if self.is_node_limited(node, None) {
            self.mark_closed(node);
            return vec![];
        }
        let children = (self.children)(node);
        let mut marked = vec![];
        for child in children {
            if !self.marking_filter_matches(&child) {
                continue;
            }
            // Mark a child node as unexpanded if it has children and has not already been expanded
            if (self.num_children)(&child) > 0 && !self.is_expanded(&child) {
                self.mark_unexpanded(&child);
            } else {
                self.mark_expanded(&child);
            }
            marked.push(child);
        }
        marked
    }

    /// markPartialTree()
    pub fn mark_partial_tree(&mut self) {
        let threshold = self.node_count_threshold;
        let root = self.root.clone();
        self.clear_marks();
        self.mark_unexpanded(&root);
        // ArrayLib::iterateVolatile(): the list grows while it is walked
        let mut i = 0;
        while i < self.marked_order.len() {
            let node = self.marked[&self.marked_order[i]].clone();
            let children = self.mark_children(&node);
            if threshold > 0 && self.marked_order.len() > threshold {
                // Undo marking children as opened since they're lazy loaded
                for child in &children {
                    self.mark_closed(child);
                }
                break;
            }
            i += 1;
        }
    }

    /// markById()
    pub fn mark_by_id(&mut self, id: i64, open: bool) -> bool {
        let Some(node) = self.marked.get(&id).cloned() else { return false };
        self.mark_children(&node);
        if open {
            self.mark_opened(&node);
        }
        true
    }

    /// markToExpose(): `ancestors` from the root down, the node itself last
    pub fn mark_to_expose(&mut self, ancestors_root_first: &[i64]) {
        for id in ancestors_root_first {
            self.mark_by_id(*id, true);
        }
    }

    /// markingClasses()
    pub fn marking_classes(&self, node: &N) -> String {
        let mut classes = vec![];
        if !self.is_expanded(node) {
            classes.push("unexpanded");
        }
        // Set jstree open state, or mark it as a leaf (closed) if there are no children
        if (self.num_children)(node) == 0 {
            classes.push("jstree-leaf closed");
        } else if self.is_tree_opened(node) {
            classes.push("jstree-open");
        } else {
            classes.push("jstree-closed closed");
        }
        classes.join(" ")
    }

    /// getSubtree() from the root
    pub fn get_tree(&self) -> Subtree<N> {
        self.get_subtree(&self.root, 0)
    }

    /// getSubtree()
    pub fn get_subtree(&self, node: &N, depth: usize) -> Subtree<N> {
        let num_children = (self.num_children)(node);
        let limited = self.is_node_limited(node, Some(num_children));
        let expanded = self.is_expanded(node);
        let count = if limited && num_children > self.max_child_nodes { 0 } else { num_children };
        let mut out = Subtree {
            node: node.clone(),
            marked: self.is_marked(node),
            expanded,
            opened: self.is_tree_opened(node),
            depth,
            count,
            limited,
            children: vec![],
        };
        // Don't iterate children if past limit or not expanded (requires subsequent request to get)
        if limited || !expanded {
            return out;
        }
        for child in (self.children)(node) {
            if self.is_marked(&child) {
                out.children.push(self.get_subtree(&child, depth + 1));
            }
        }
        out
    }
}
