//! `Egulias\EmailValidator\EmailLexer` – the tokens of an email (doctrine/lexer's AbstractLexer with
//! the email's patterns and token types), plus the current and previous token and the recording of
//! the values moved over.

use lexer::{AbstractLexer, LexerType, Token};

//ASCII values
/// `EmailLexer::S_EMPTY`.
pub const S_EMPTY: i32 = -1;
/// `EmailLexer::C_NUL`.
pub const C_NUL: i32 = 0;
/// `EmailLexer::S_HTAB`.
pub const S_HTAB: i32 = 9;
/// `EmailLexer::S_LF`.
pub const S_LF: i32 = 10;
/// `EmailLexer::S_CR`.
pub const S_CR: i32 = 13;
/// `EmailLexer::S_SP`.
pub const S_SP: i32 = 32;
/// `EmailLexer::EXCLAMATION`.
pub const EXCLAMATION: i32 = 33;
/// `EmailLexer::S_DQUOTE`.
pub const S_DQUOTE: i32 = 34;
/// `EmailLexer::NUMBER_SIGN`.
pub const NUMBER_SIGN: i32 = 35;
/// `EmailLexer::DOLLAR`.
pub const DOLLAR: i32 = 36;
/// `EmailLexer::PERCENTAGE`.
pub const PERCENTAGE: i32 = 37;
/// `EmailLexer::AMPERSAND`.
pub const AMPERSAND: i32 = 38;
/// `EmailLexer::S_SQUOTE`.
pub const S_SQUOTE: i32 = 39;
/// `EmailLexer::S_OPENPARENTHESIS`.
pub const S_OPENPARENTHESIS: i32 = 40;
/// `EmailLexer::S_CLOSEPARENTHESIS`.
pub const S_CLOSEPARENTHESIS: i32 = 41;
/// `EmailLexer::ASTERISK`.
pub const ASTERISK: i32 = 42;
/// `EmailLexer::S_PLUS`.
pub const S_PLUS: i32 = 43;
/// `EmailLexer::S_COMMA`.
pub const S_COMMA: i32 = 44;
/// `EmailLexer::S_HYPHEN`.
pub const S_HYPHEN: i32 = 45;
/// `EmailLexer::S_DOT`.
pub const S_DOT: i32 = 46;
/// `EmailLexer::S_SLASH`.
pub const S_SLASH: i32 = 47;
/// `EmailLexer::S_COLON`.
pub const S_COLON: i32 = 58;
/// `EmailLexer::S_SEMICOLON`.
pub const S_SEMICOLON: i32 = 59;
/// `EmailLexer::S_LOWERTHAN`.
pub const S_LOWERTHAN: i32 = 60;
/// `EmailLexer::S_EQUAL`.
pub const S_EQUAL: i32 = 61;
/// `EmailLexer::S_GREATERTHAN`.
pub const S_GREATERTHAN: i32 = 62;
/// `EmailLexer::QUESTIONMARK`.
pub const QUESTIONMARK: i32 = 63;
/// `EmailLexer::S_AT`.
pub const S_AT: i32 = 64;
/// `EmailLexer::S_OPENBRACKET`.
pub const S_OPENBRACKET: i32 = 91;
/// `EmailLexer::S_BACKSLASH`.
pub const S_BACKSLASH: i32 = 92;
/// `EmailLexer::S_CLOSEBRACKET`.
pub const S_CLOSEBRACKET: i32 = 93;
/// `EmailLexer::CARET`.
pub const CARET: i32 = 94;
/// `EmailLexer::S_UNDERSCORE`.
pub const S_UNDERSCORE: i32 = 95;
/// `EmailLexer::S_BACKTICK`.
pub const S_BACKTICK: i32 = 96;
/// `EmailLexer::S_OPENCURLYBRACES`.
pub const S_OPENCURLYBRACES: i32 = 123;
/// `EmailLexer::S_PIPE`.
pub const S_PIPE: i32 = 124;
/// `EmailLexer::S_CLOSECURLYBRACES`.
pub const S_CLOSECURLYBRACES: i32 = 125;
/// `EmailLexer::S_TILDE`.
pub const S_TILDE: i32 = 126;
/// `EmailLexer::C_DEL`.
pub const C_DEL: i32 = 127;
/// `EmailLexer::INVERT_QUESTIONMARK`.
pub const INVERT_QUESTIONMARK: i32 = 168;
/// `EmailLexer::INVERT_EXCLAMATION`.
pub const INVERT_EXCLAMATION: i32 = 173;
/// `EmailLexer::GENERIC`.
pub const GENERIC: i32 = 300;
/// `EmailLexer::S_IPV6TAG`.
pub const S_IPV6TAG: i32 = 301;
/// `EmailLexer::INVALID`.
pub const INVALID: i32 = 302;
/// `EmailLexer::CRLF`.
pub const CRLF: i32 = 1310;
/// `EmailLexer::S_DOUBLECOLON`.
pub const S_DOUBLECOLON: i32 = 5858;
/// `EmailLexer::ASCII_INVALID_FROM`.
pub const ASCII_INVALID_FROM: i32 = 127;
/// `EmailLexer::ASCII_INVALID_TO`.
pub const ASCII_INVALID_TO: i32 = 199;

/// protected $charValue
const CHAR_VALUE: &[(&str, i32)] = &[
    ("{", S_OPENCURLYBRACES),
    ("}", S_CLOSECURLYBRACES),
    ("(", S_OPENPARENTHESIS),
    (")", S_CLOSEPARENTHESIS),
    ("<", S_LOWERTHAN),
    (">", S_GREATERTHAN),
    ("[", S_OPENBRACKET),
    ("]", S_CLOSEBRACKET),
    (":", S_COLON),
    (";", S_SEMICOLON),
    ("@", S_AT),
    ("\\", S_BACKSLASH),
    ("/", S_SLASH),
    (",", S_COMMA),
    (".", S_DOT),
    ("'", S_SQUOTE),
    ("`", S_BACKTICK),
    ("\"", S_DQUOTE),
    ("-", S_HYPHEN),
    ("::", S_DOUBLECOLON),
    (" ", S_SP),
    ("\t", S_HTAB),
    ("\r", S_CR),
    ("\n", S_LF),
    ("\r\n", CRLF),
    ("IPv6", S_IPV6TAG),
    ("", S_EMPTY),
    // '\0' in single quotes: a backslash and a zero
    ("\\0", C_NUL),
    ("*", ASTERISK),
    ("!", EXCLAMATION),
    ("&", AMPERSAND),
    ("^", CARET),
    ("$", DOLLAR),
    ("%", PERCENTAGE),
    ("~", S_TILDE),
    ("|", S_PIPE),
    ("_", S_UNDERSCORE),
    ("=", S_EQUAL),
    ("+", S_PLUS),
    ("¿", INVERT_QUESTIONMARK),
    ("?", QUESTIONMARK),
    ("#", NUMBER_SIGN),
    ("¡", INVERT_EXCLAMATION),
];

/// The values isInvalidChar() accepts (anything but Symbol and Other characters).
pub const INVALID_CHARS_REGEX: &str = r"(?i)[^\p{S}\p{C}\p{Cc}]+";

/// Control characters (`\p{Cc}`), for the UTF-8 check of a value.
pub const VALID_UTF8_REGEX: &str = r"\p{Cc}+";

/// `getCatchablePatterns()`.
pub const CATCHABLE_PATTERNS: [&str; 7] = [
    "[a-zA-Z]+[46]?", //ASCII and domain literal
    r"[^\x00-\x7F]",  //UTF-8
    "[0-9]+",
    r"\r\n",
    "::",
    r"\s+?",
    ".",
];

/// `getNonCatchablePatterns()`.
pub const NON_CATCHABLE_PATTERNS: [&str; 1] = [r"[\xA0-\xff]+"];

/// `getModifiers()`.
pub const MODIFIERS: &str = "iu";

/// The typing half of the lexer (getType() and the flag it sets)
#[derive(Clone, Debug, Default)]
struct Typer {
    has_invalid_tokens: bool,
}

impl LexerType for Typer {
    fn get_catchable_patterns(&self) -> Vec<&'static str> {
        CATCHABLE_PATTERNS.to_vec()
    }
    fn get_non_catchable_patterns(&self) -> Vec<&'static str> {
        NON_CATCHABLE_PATTERNS.to_vec()
    }
    fn get_modifiers(&self) -> &'static str {
        MODIFIERS
    }
    /// getType(&$value): a Rust string is UTF-8, so mb_convert_encoding() from Windows-1252 changes
    /// nothing (it only touches values that are not UTF-8)
    fn get_type(&mut self, value: &mut String) -> i32 {
        let encoded = value.as_str();
        if let Some((_, t)) = CHAR_VALUE.iter().find(|(c, _)| *c == encoded) {
            return *t;
        }
        if encoded == "\0" {
            return C_NUL;
        }
        if is_invalid_char(encoded) {
            self.has_invalid_tokens = true;
            return INVALID;
        }
        GENERIC
    }
}

/// isInvalidChar(): only Symbol and Other (control, format, unassigned …) characters
fn is_invalid_char(value: &str) -> bool {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    !RE.get_or_init(|| regex::Regex::new(INVALID_CHARS_REGEX).unwrap()).is_match(value)
}

fn null_token() -> Token {
    Token::new("", S_EMPTY, 0)
}

/// `EmailLexer`: the doctrine lexer typed for emails, with the current and the previous token.
#[derive(Clone, Debug)]
pub struct EmailLexer {
    base: AbstractLexer,
    typer: Typer,
    previous: Token,
    /// The current token (`$current`).
    pub current: Token,
    accumulator: String,
    has_to_record: bool,
}

impl Default for EmailLexer {
    fn default() -> Self {
        EmailLexer::new()
    }
}

impl EmailLexer {
    /// A lexer without input.
    pub fn new() -> EmailLexer {
        let mut base = AbstractLexer::default();
        base.lookahead = None;
        EmailLexer { base, typer: Typer::default(), previous: null_token(), current: null_token(), accumulator: String::new(), has_to_record: false }
    }

    /// `$token === $this->nullToken`: no scanned token is empty
    fn is_null(token: &Token) -> bool {
        token.type_ == S_EMPTY && token.value.is_empty()
    }

    /// setInput($input)
    pub fn set_input(&mut self, input: &str) {
        self.reset();
        self.base.set_input(input, &mut self.typer);
    }

    /// reset()
    pub fn reset(&mut self) {
        self.typer.has_invalid_tokens = false;
        self.base.reset();
        self.current = null_token();
        self.previous = null_token();
    }

    /// find($type): a copy of the lexer skips to the type (Err: UnexpectedValueException "$type not
    /// found")
    pub fn find(&self, type_: i32) -> Result<bool, String> {
        let mut search = self.clone();
        search.skip_until(type_);
        if search.base.lookahead.is_none() {
            return Err(format!("{type_} not found"));
        }
        Ok(true)
    }

    /// skipUntil($type) (AbstractLexer's, with this lexer's moveNext())
    pub fn skip_until(&mut self, type_: i32) {
        while self.base.lookahead.as_ref().is_some_and(|t| !t.is_a(&[type_])) {
            self.move_next();
        }
    }

    /// moveNext()
    pub fn move_next(&mut self) -> bool {
        if self.has_to_record && Self::is_null(&self.previous) {
            self.accumulator.push_str(&self.current.value);
        }

        self.previous = self.current.clone();

        if self.base.lookahead.is_none() {
            self.base.lookahead = Some(null_token());
        }

        let has_next = self.base.move_next();
        self.current = self.base.token.clone().unwrap_or_else(null_token);

        if self.has_to_record {
            self.accumulator.push_str(&self.current.value);
        }

        has_next
    }

    /// isNextToken($type)
    pub fn is_next_token(&self, type_: i32) -> bool {
        self.base.is_next_token(type_)
    }

    /// isNextTokenAny($types)
    pub fn is_next_token_any(&self, types: &[i32]) -> bool {
        self.base.is_next_token_any(types)
    }

    /// public $lookahead
    pub fn lookahead(&self) -> Option<&Token> {
        self.base.lookahead.as_ref()
    }

    /// hasInvalidTokens()
    pub fn has_invalid_tokens(&self) -> bool {
        self.typer.has_invalid_tokens
    }

    /// getPrevious()
    pub fn get_previous(&self) -> &Token {
        &self.previous
    }

    /// getAccumulatedValues()
    pub fn get_accumulated_values(&self) -> &str {
        &self.accumulator
    }

    /// startRecording()
    pub fn start_recording(&mut self) {
        self.has_to_record = true;
    }

    /// stopRecording()
    pub fn stop_recording(&mut self) {
        self.has_to_record = false;
    }

    /// clearRecorded()
    pub fn clear_recorded(&mut self) {
        self.accumulator.clear();
    }

    /// isUTF8Invalid(): `preg_match() !== false`, true for any string
    pub fn is_utf8_invalid(&self, _value: &str) -> bool {
        true
    }

    /// getType($value)
    pub fn get_type(&mut self, value: &mut String) -> i32 {
        self.typer.get_type(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(s: &str) -> Vec<(String, i32)> {
        let mut l = EmailLexer::new();
        l.set_input(s);
        let mut out = vec![];
        l.move_next();
        while l.move_next() || !EmailLexer::is_null(&l.current) {
            out.push((l.current.value.clone(), l.current.type_));
            if l.lookahead().is_none() {
                break;
            }
        }
        out
    }

    #[test]
    fn tokens() {
        let t = types("ab.c9@IPv6::1 \r\nñ€");
        let v: Vec<&str> = t.iter().map(|(v, _)| v.as_str()).collect();
        assert_eq!(v, vec!["ab", ".", "c", "9", "@", "IPv6", "::", "1", " ", "\r\n", "ñ", "€"]);
        let ty: Vec<i32> = t.iter().map(|(_, t)| *t).collect();
        assert_eq!(ty, vec![GENERIC, S_DOT, GENERIC, GENERIC, S_AT, S_IPV6TAG, S_DOUBLECOLON, GENERIC, S_SP, CRLF, GENERIC, INVALID]);
    }
}
