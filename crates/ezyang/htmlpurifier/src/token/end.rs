//! `HTMLPurifier_Token_End`: concrete end token class.
//!
//! WARNING: End tokens generally do not have attributes. Code that relies on this behavior is
//! unspecified.

use crate::node::NodeRef;
use crate::php::PArray;
use crate::token::{tag, Token, TokenKind, TokenRef};

/// `new HTMLPurifier_Token_End($name, $attr, $line, $col, $armor)`
pub fn new(name: &str, attr: PArray<String>, line: Option<i64>, col: Option<i64>, armor: PArray<bool>) -> Token {
    tag::new(TokenKind::End, name, attr, line, col, armor)
}

/// `new HTMLPurifier_Token_End($name)` as a shared token
pub fn make(name: &str) -> TokenRef {
    new(name, PArray::new(), None, None, PArray::new()).into_ref()
}

/// `toNode()` throws: end tokens have no node
pub fn to_node(_t: &Token) -> NodeRef {
    crate::php::throw("Exception", "HTMLPurifier_Token_End->toNode not supported!")
}
