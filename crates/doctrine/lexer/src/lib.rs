//! doctrine/lexer: the base of the regex lexers (`Doctrine\Common\Lexer`).

pub mod abstract_lexer;
pub mod token;

pub use abstract_lexer::{AbstractLexer, LexerType};
pub use token::Token;
