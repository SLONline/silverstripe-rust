//! `HTMLPurifier_Node_Element`: concrete element node class.

use std::cell::RefCell;
use std::rc::Rc;

use crate::node::{Node, NodeKind, NodeRef};
use crate::php::PArray;
use crate::token::{self, TokenRef};

/// `new HTMLPurifier_Node_Element($name, $attr, $line, $col, $armor)`
pub fn new(name: &str, attr: PArray<String>, line: Option<i64>, col: Option<i64>, armor: PArray<bool>) -> NodeRef {
    let mut n = Node::blank(NodeKind::Element);
    n.name = name.to_string();
    n.attr = attr;
    n.line = line;
    n.col = col;
    n.armor = armor;
    Rc::new(RefCell::new(n))
}

/// `toTokenPair()`: an empty token, or a start and an end token
pub fn to_token_pair(n: &Node) -> (TokenRef, Option<TokenRef>) {
    if n.empty {
        (token::empty::new(&n.name, n.attr.clone(), n.line, n.col, n.armor.clone()).into_ref(), None)
    } else {
        let start = token::start::new(&n.name, n.attr.clone(), n.line, n.col, n.armor.clone()).into_ref();
        let end = token::end::new(&n.name, PArray::new(), n.end_line, n.end_col, n.end_armor.clone()).into_ref();
        (start, Some(end))
    }
}
