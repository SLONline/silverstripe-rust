//! `HTMLPurifier_TokenFactory`: factory for token generation (cloning prototypes is faster than
//! constructing in PHP; here it simply constructs).

use crate::php::PArray;
use crate::token::{self, TokenRef};

/// `HTMLPurifier_TokenFactory`
#[derive(Clone, Copy, Debug, Default)]
pub struct TokenFactory;

impl TokenFactory {
    /// `new HTMLPurifier_TokenFactory()`
    pub fn new() -> Self {
        TokenFactory
    }
    /// Creates a HTMLPurifier_Token_Start.
    pub fn create_start(&self, name: &str, attr: PArray<String>) -> TokenRef {
        token::start::make(name, attr)
    }
    /// Creates a HTMLPurifier_Token_End.
    pub fn create_end(&self, name: &str) -> TokenRef {
        token::end::make(name)
    }
    /// Creates a HTMLPurifier_Token_Empty.
    pub fn create_empty(&self, name: &str, attr: PArray<String>) -> TokenRef {
        token::empty::make(name, attr)
    }
    /// Creates a HTMLPurifier_Token_Text.
    pub fn create_text(&self, data: &str) -> TokenRef {
        token::text::make(data)
    }
    /// Creates a HTMLPurifier_Token_Comment.
    pub fn create_comment(&self, data: &str) -> TokenRef {
        token::comment::make(data)
    }
}
