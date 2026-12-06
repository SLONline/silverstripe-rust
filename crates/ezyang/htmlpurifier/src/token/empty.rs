//! `HTMLPurifier_Token_Empty`: concrete empty token class.

use crate::node::NodeRef;
use crate::php::PArray;
use crate::token::{tag, Token, TokenKind, TokenRef};

/// `new HTMLPurifier_Token_Empty($name, $attr, $line, $col, $armor)`
pub fn new(name: &str, attr: PArray<String>, line: Option<i64>, col: Option<i64>, armor: PArray<bool>) -> Token {
    tag::new(TokenKind::Empty, name, attr, line, col, armor)
}

/// `new HTMLPurifier_Token_Empty($name, $attr)` as a shared token
pub fn make(name: &str, attr: PArray<String>) -> TokenRef {
    new(name, attr, None, None, PArray::new()).into_ref()
}

/// `toNode()`: the element node, marked empty
pub fn to_node(t: &Token) -> NodeRef {
    let n = tag::to_node(t);
    n.borrow_mut().empty = true;
    n
}
