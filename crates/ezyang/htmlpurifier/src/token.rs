//! `HTMLPurifier_Token`: abstract base token class that all others inherit from.
//!
//! The token classes (Start, End, Empty, Text, Comment, and the abstract Tag) share one struct; the
//! class is [`TokenKind`]. Tokens are objects with identity in PHP (the stack, injectors and `$token->start`
//! refer to the same token), so they live behind `Rc<RefCell<_>>`.

pub mod comment;
pub mod empty;
pub mod end;
pub mod start;
pub mod tag;
pub mod text;

use std::cell::RefCell;
use std::rc::Rc;

use crate::node::NodeRef;
use crate::php::PArray;

/// A shared token
pub type TokenRef = Rc<RefCell<Token>>;

/// The concrete token class
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// HTMLPurifier_Token_Start
    Start,
    /// HTMLPurifier_Token_End
    End,
    /// HTMLPurifier_Token_Empty
    Empty,
    /// HTMLPurifier_Token_Text
    Text,
    /// HTMLPurifier_Token_Comment
    Comment,
}

/// A token (all classes' properties).
#[derive(Clone, Debug)]
pub struct Token {
    /// the class
    pub kind: TokenKind,
    /// Line number node was on in source document. Null if unknown.
    pub line: Option<i64>,
    /// Column of line node was on in source document. Null if unknown.
    pub col: Option<i64>,
    /// Lookup array of processing that this token is exempt from.
    pub armor: PArray<bool>,
    /// Used during MakeWellFormed: the injectors (by index) that already handled this token.
    pub skip: PArray<bool>,
    /// Used during MakeWellFormed: the injector that rewound to this token.
    pub rewind: Option<i64>,
    /// Used during MakeWellFormed: is this a carried-over formatting element?
    pub carryover: Option<bool>,
    /// tags: the lower-case tag name; text: `#PCDATA`; comments: none (empty)
    pub name: String,
    /// tags: associative array of the tag's attributes
    pub attr: PArray<String>,
    /// tags: `$is_tag`
    pub is_tag: bool,
    /// text and comments: the data
    pub data: String,
    /// text and comments: whether the data is only whitespace (always true for comments)
    pub is_whitespace: bool,
    /// end tokens: the start token this one closes (set by MakeWellFormed)
    pub start: Option<TokenRef>,
}

impl Token {
    pub(crate) fn blank(kind: TokenKind) -> Token {
        Token {
            kind,
            line: None,
            col: None,
            armor: PArray::new(),
            skip: PArray::new(),
            rewind: None,
            carryover: None,
            name: String::new(),
            attr: PArray::new(),
            is_tag: false,
            data: String::new(),
            is_whitespace: false,
            start: None,
        }
    }
    /// wraps the token in a shared reference
    pub fn into_ref(self) -> TokenRef {
        Rc::new(RefCell::new(self))
    }
    /// `instanceof HTMLPurifier_Token_Start`
    pub fn is_start(&self) -> bool {
        self.kind == TokenKind::Start
    }
    /// `instanceof HTMLPurifier_Token_End`
    pub fn is_end(&self) -> bool {
        self.kind == TokenKind::End
    }
    /// `instanceof HTMLPurifier_Token_Empty`
    pub fn is_empty(&self) -> bool {
        self.kind == TokenKind::Empty
    }
    /// `instanceof HTMLPurifier_Token_Text`
    pub fn is_text(&self) -> bool {
        self.kind == TokenKind::Text
    }
    /// `instanceof HTMLPurifier_Token_Comment`
    pub fn is_comment(&self) -> bool {
        self.kind == TokenKind::Comment
    }
    /// `instanceof HTMLPurifier_Token_Tag`
    pub fn is_tag_class(&self) -> bool {
        matches!(self.kind, TokenKind::Start | TokenKind::End | TokenKind::Empty)
    }
    /// the deprecated `$token->type` ('start', 'empty', 'end', 'text', 'comment')
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            TokenKind::Start => "start",
            TokenKind::Empty => "empty",
            TokenKind::End => "end",
            TokenKind::Text => "text",
            TokenKind::Comment => "comment",
        }
    }
    /// Sets the position of the token in the source document.
    pub fn position(&mut self, l: Option<i64>, c: Option<i64>) {
        self.line = l;
        self.col = c;
    }
    /// Convenience function for DirectLex settings line/col position.
    pub fn raw_position(&mut self, l: i64, c: i64) {
        let l = if c == -1 { l + 1 } else { l };
        self.line = Some(l);
        self.col = Some(c);
    }
    /// Converts a token into its corresponding node.
    pub fn to_node(&self) -> NodeRef {
        match self.kind {
            TokenKind::Start => tag::to_node(self),
            TokenKind::Empty => empty::to_node(self),
            TokenKind::End => end::to_node(self),
            TokenKind::Text => text::to_node(self),
            TokenKind::Comment => comment::to_node(self),
        }
    }
}
