//! `Doctrine\Common\Lexer\AbstractLexer` – splits the input with one regex made of the catchable
//! (captured) and non-catchable patterns of the lexer, types each piece and walks the tokens with a
//! lookahead and a peek position.
//!
//! The PHP subclass provides the patterns and getType(); in Rust that is [`LexerType`], passed to the
//! methods that type values.

use std::rc::Rc;

use super::token::Token;

/// The abstract methods of a lexer
pub trait LexerType {
    /// getCatchablePatterns()
    fn get_catchable_patterns(&self) -> Vec<&'static str>;
    /// getNonCatchablePatterns()
    fn get_non_catchable_patterns(&self) -> Vec<&'static str>;
    /// getModifiers()
    fn get_modifiers(&self) -> &'static str {
        "iu"
    }
    /// getType(&$value)
    fn get_type(&mut self, value: &mut String) -> i32;
}

/// The state of a lexer: the input, its scanned tokens, the current position and the peek position.
#[derive(Clone, Debug, Default)]
pub struct AbstractLexer {
    /// Lexer original input string
    input: String,
    /// Array of scanned tokens
    tokens: Rc<Vec<Token>>,
    /// Current lexer position in input string
    position: usize,
    /// Current peek of current lexer position
    peek: usize,
    /// The next token in the input
    pub lookahead: Option<Token>,
    /// The last matched/seen token
    pub token: Option<Token>,
    /// Composed regex for input parsing
    regex: Option<String>,
}

impl AbstractLexer {
    /// setInput($input): reset and scan the input (`reset` is the subclass's reset(), called by PHP's
    /// `$this->reset()`)
    pub fn set_input(&mut self, input: &str, lexer: &mut dyn LexerType) {
        self.input = input.to_string();
        self.tokens = Rc::new(vec![]);
        self.reset();
        self.scan(input, lexer);
    }

    /// reset()
    pub fn reset(&mut self) {
        self.lookahead = None;
        self.token = None;
        self.peek = 0;
        self.position = 0;
    }

    /// resetPeek()
    pub fn reset_peek(&mut self) {
        self.peek = 0;
    }

    /// resetPosition($position)
    pub fn reset_position(&mut self, position: usize) {
        self.position = self.find_token_index_at_or_after_offset(position);
    }

    fn find_token_index_at_or_after_offset(&self, offset: usize) -> usize {
        self.tokens.iter().position(|t| t.position >= offset).unwrap_or(self.tokens.len())
    }

    /// getInputUntilPosition($position)
    pub fn get_input_until_position(&self, position: usize) -> String {
        String::from_utf8_lossy(&self.input.as_bytes()[..position.min(self.input.len())]).into_owned()
    }

    /// isNextToken($type)
    pub fn is_next_token(&self, type_: i32) -> bool {
        self.lookahead.as_ref().is_some_and(|t| t.is_a(&[type_]))
    }

    /// isNextTokenAny($types)
    pub fn is_next_token_any(&self, types: &[i32]) -> bool {
        self.lookahead.as_ref().is_some_and(|t| t.is_a(types))
    }

    /// moveNext()
    pub fn move_next(&mut self) -> bool {
        self.peek = 0;
        self.token = self.lookahead.take();
        self.lookahead = self.tokens.get(self.position).cloned();
        if self.lookahead.is_some() {
            self.position += 1;
        }
        self.lookahead.is_some()
    }

    /// isA($value, $token)
    pub fn is_a(&self, value: &str, token: i32, lexer: &mut dyn LexerType) -> bool {
        lexer.get_type(&mut value.to_string()) == token
    }

    /// peek()
    pub fn peek(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.position + self.peek).cloned();
        if t.is_some() {
            self.peek += 1;
        }
        t
    }

    /// glimpse()
    pub fn glimpse(&mut self) -> Option<Token> {
        let peek = self.peek();
        self.peek = 0;
        peek
    }

    /// scan($input): `preg_split('/(catchable)|(…)|non-catchable/modifiers', PREG_SPLIT_NO_EMPTY |
    /// PREG_SPLIT_DELIM_CAPTURE | PREG_SPLIT_OFFSET_CAPTURE)`
    fn scan(&mut self, input: &str, lexer: &mut dyn LexerType) {
        if self.regex.is_none() {
            let flags: String = lexer.get_modifiers().chars().filter(|c| matches!(c, 'i' | 'm' | 's' | 'x')).collect();
            self.regex = Some(format!(
                "{}(?:({})|{})",
                if flags.is_empty() { String::new() } else { format!("(?{flags})") },
                lexer.get_catchable_patterns().join(")|("),
                lexer.get_non_catchable_patterns().join("|")
            ));
        }
        let re = compiled(self.regex.as_ref().unwrap());
        let mut pieces: Vec<(String, usize)> = vec![];
        let mut last = 0;
        for caps in re.captures_iter(input) {
            let m = caps.get(0).unwrap();
            if m.start() > last {
                pieces.push((input[last..m.start()].to_string(), last));
            }
            for g in caps.iter().skip(1).flatten() {
                if !g.as_str().is_empty() {
                    pieces.push((g.as_str().to_string(), g.start()));
                }
            }
            last = m.end();
        }
        if last < input.len() {
            pieces.push((input[last..].to_string(), last));
        }
        let mut tokens = vec![];
        for (mut first_match, position) in pieces {
            // Must remain before 'value' assignment since it can change content
            let type_ = lexer.get_type(&mut first_match);
            tokens.push(Token::new(&first_match, type_, position));
        }
        self.tokens = Rc::new(tokens);
    }
}

/// the compiled regex of a pattern (compiled once per process)
fn compiled(pattern: &str) -> regex::Regex {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, regex::Regex>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache.entry(pattern.to_string()).or_insert_with(|| regex::Regex::new(pattern).expect("lexer regex")).clone()
}
