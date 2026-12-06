//! `HTMLPurifier_Token_Start`: concrete start token class.

use crate::php::PArray;
use crate::token::{tag, Token, TokenKind, TokenRef};

/// `new HTMLPurifier_Token_Start($name, $attr, $line, $col, $armor)`
pub fn new(name: &str, attr: PArray<String>, line: Option<i64>, col: Option<i64>, armor: PArray<bool>) -> Token {
    tag::new(TokenKind::Start, name, attr, line, col, armor)
}

/// `new HTMLPurifier_Token_Start($name, $attr)` as a shared token
pub fn make(name: &str, attr: PArray<String>) -> TokenRef {
    new(name, attr, None, None, PArray::new()).into_ref()
}
