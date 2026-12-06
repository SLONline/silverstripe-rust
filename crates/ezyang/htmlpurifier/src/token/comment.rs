//! `HTMLPurifier_Token_Comment`: concrete comment token class. Generally will be ignored.

use crate::node::{comment, NodeRef};
use crate::token::{Token, TokenKind, TokenRef};

/// `new HTMLPurifier_Token_Comment($data, $line, $col)`
pub fn new(data: &str, line: Option<i64>, col: Option<i64>) -> Token {
    let mut t = Token::blank(TokenKind::Comment);
    t.data = data.to_string();
    t.is_whitespace = true;
    t.line = line;
    t.col = col;
    t
}

/// `new HTMLPurifier_Token_Comment($data)` as a shared token
pub fn make(data: &str) -> TokenRef {
    new(data, None, None).into_ref()
}

/// `toNode()`
pub fn to_node(t: &Token) -> NodeRef {
    comment::new(&t.data, t.line, t.col)
}
