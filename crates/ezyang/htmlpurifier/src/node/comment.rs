//! `HTMLPurifier_Node_Comment`: concrete comment node class.

use std::cell::RefCell;
use std::rc::Rc;

use crate::node::{Node, NodeKind, NodeRef};

/// `new HTMLPurifier_Node_Comment($data, $line, $col)`
pub fn new(data: &str, line: Option<i64>, col: Option<i64>) -> NodeRef {
    let mut n = Node::blank(NodeKind::Comment);
    n.data = data.to_string();
    n.is_whitespace = true;
    n.line = line;
    n.col = col;
    Rc::new(RefCell::new(n))
}
