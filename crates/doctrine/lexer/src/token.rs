//! `Doctrine\Common\Lexer\Token` – a token's value, type and byte position in the input.

/// A token of the input (`Doctrine\Common\Lexer\Token`).
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// The string value of the token in the input string
    pub value: String,
    /// The type of the token (identifier, numeric, string, input parameter, none)
    pub type_: i32,
    /// The position of the token in the input string
    pub position: usize,
}

impl Token {
    /// `new Token($value, $type, $position)`.
    pub fn new(value: &str, type_: i32, position: usize) -> Token {
        Token { value: value.to_string(), type_, position }
    }

    /// isA(...$types)
    pub fn is_a(&self, types: &[i32]) -> bool {
        types.contains(&self.type_)
    }
}
