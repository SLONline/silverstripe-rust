//! `HTMLPurifier_Node`: abstract base node class that all others inherit from.
//!
//! Why do we not use the DOM extension? (1) It is not always available, (2) it has funny constraints
//! on the data it can represent, whereas we want a maximally flexible representation, and (3) its
//! interface is a bit cumbersome.
//!
//! The node classes (Element, Text, Comment) share one struct; nodes are shared objects in PHP, so they
//! live behind `Rc<RefCell<_>>`.

pub mod comment;
pub mod element;
pub mod text;

use std::cell::RefCell;
use std::rc::Rc;

use crate::php::PArray;
use crate::token::{self, TokenRef};

/// A shared node
pub type NodeRef = Rc<RefCell<Node>>;

/// The concrete node class
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// HTMLPurifier_Node_Element
    Element,
    /// HTMLPurifier_Node_Text
    Text,
    /// HTMLPurifier_Node_Comment
    Comment,
}

/// A node (all classes' properties).
#[derive(Clone, Debug)]
pub struct Node {
    /// the class
    pub kind: NodeKind,
    /// Line number of the start token in the source document
    pub line: Option<i64>,
    /// Column number of the start token in the source document. Null if unknown.
    pub col: Option<i64>,
    /// Lookup array of processing that this token is exempt from.
    pub armor: PArray<bool>,
    /// When true, this node should be ignored as non-existent.
    pub dead: bool,
    /// element: the lower-case name of the tag; text: `#PCDATA`
    pub name: String,
    /// element: associative array of the tag's attributes
    pub attr: PArray<String>,
    /// element: list of child elements
    pub children: Vec<NodeRef>,
    /// element: does this use the `<xml-style/>` form or the `</html-style>` form?
    pub empty: bool,
    /// element: position of the end tag
    pub end_col: Option<i64>,
    /// element: line of the end tag
    pub end_line: Option<i64>,
    /// element: armor of the end tag
    pub end_armor: PArray<bool>,
    /// text and comment: the data
    pub data: String,
    /// text and comment: whether the data is whitespace only
    pub is_whitespace: bool,
}

impl Node {
    pub(crate) fn blank(kind: NodeKind) -> Node {
        Node {
            kind,
            line: None,
            col: None,
            armor: PArray::new(),
            dead: false,
            name: String::new(),
            attr: PArray::new(),
            children: Vec::new(),
            empty: false,
            end_col: None,
            end_line: None,
            end_armor: PArray::new(),
            data: String::new(),
            is_whitespace: false,
        }
    }
    /// `instanceof HTMLPurifier_Node_Element`
    pub fn is_element(&self) -> bool {
        self.kind == NodeKind::Element
    }
    /// `instanceof HTMLPurifier_Node_Text`
    pub fn is_text(&self) -> bool {
        self.kind == NodeKind::Text
    }
    /// `instanceof HTMLPurifier_Node_Comment`
    pub fn is_comment(&self) -> bool {
        self.kind == NodeKind::Comment
    }
    /// Returns a pair of start and end tokens, where the end token is null if it is not necessary.
    pub fn to_token_pair(&self) -> (TokenRef, Option<TokenRef>) {
        match self.kind {
            NodeKind::Element => element::to_token_pair(self),
            NodeKind::Text => (token::text::new(&self.data, self.line, self.col).into_ref(), None),
            NodeKind::Comment => (token::comment::new(&self.data, self.line, self.col).into_ref(), None),
        }
    }
}
