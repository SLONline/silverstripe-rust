//! `HTMLPurifier_Token_Tag`: abstract class of a tag token (start, end or empty), and stores data
//! specific to tags.

use crate::node::{element, NodeRef};
use crate::php::{self, Key, PArray};
use crate::token::{Token, TokenKind};

/// `HTMLPurifier_Token_Tag::__construct($name, $attr, $line, $col, $armor)` for the given class
pub fn new(kind: TokenKind, name: &str, attr: PArray<String>, line: Option<i64>, col: Option<i64>, armor: PArray<bool>) -> Token {
    let mut t = Token::blank(kind);
    t.is_tag = true;
    t.name = if php::ctype_lower(name) { name.to_string() } else { php::strtolower(name) };
    let mut attr = attr;
    let keys: Vec<Key> = attr.keys().cloned().collect();
    for key in keys {
        let ks = key.as_string();
        if !php::ctype_lower(&ks) {
            let new_key = Key::from_str(&php::strtolower(&ks));
            if !attr.has(&new_key) {
                if let Some(v) = attr.get(&key).cloned() {
                    attr.set(new_key.clone(), v);
                }
            }
            if new_key != key {
                attr.remove(&key);
            }
        }
    }
    t.attr = attr;
    t.line = line;
    t.col = col;
    t.armor = armor;
    t
}

/// `toNode()`: an element node with the tag's name, attributes and position
pub fn to_node(t: &Token) -> NodeRef {
    element::new(&t.name, t.attr.clone(), t.line, t.col, t.armor.clone())
}
