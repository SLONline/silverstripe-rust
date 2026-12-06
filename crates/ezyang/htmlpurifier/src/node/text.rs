//! `HTMLPurifier_Node_Text`: concrete text node class.
//!
//! Text tokens comprise of regular parsed character data (PCDATA) and raw character data (from the
//! CDATA sections). Internally, their data is parsed with all entities expanded.

use std::cell::RefCell;
use std::rc::Rc;

use crate::node::{Node, NodeKind, NodeRef};

/// `new HTMLPurifier_Node_Text($data, $is_whitespace, $line, $col)`
pub fn new(data: &str, is_whitespace: bool, line: Option<i64>, col: Option<i64>) -> NodeRef {
    let mut n = Node::blank(NodeKind::Text);
    n.name = "#PCDATA".into();
    n.data = data.to_string();
    n.is_whitespace = is_whitespace;
    n.line = line;
    n.col = col;
    Rc::new(RefCell::new(n))
}
