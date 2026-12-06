//! `HTMLPurifier_Token_Text`: concrete text token class.
//!
//! Text tokens comprise of regular parsed character data (PCDATA) and raw character data (from the
//! CDATA sections). Internally, their data is parsed with all entities expanded.

use crate::node::{text, NodeRef};
use crate::php;
use crate::token::{Token, TokenKind, TokenRef};

/// `new HTMLPurifier_Token_Text($data, $line, $col)`
pub fn new(data: &str, line: Option<i64>, col: Option<i64>) -> Token {
    let mut t = Token::blank(TokenKind::Text);
    t.name = "#PCDATA".into();
    t.data = data.to_string();
    t.is_whitespace = php::ctype_space(data);
    t.line = line;
    t.col = col;
    t
}

/// `new HTMLPurifier_Token_Text($data)` as a shared token
pub fn make(data: &str) -> TokenRef {
    new(data, None, None).into_ref()
}

/// `toNode()`
pub fn to_node(t: &Token) -> NodeRef {
    text::new(&t.data, t.is_whitespace, t.line, t.col)
}
