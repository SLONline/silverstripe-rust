//! `Egulias\EmailValidator\Parser\LocalPart` – the part before the `@`.

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{consecutive_dot, dot_at_end, dot_at_start, expecting_atext};
use crate::result::EmailResult;
use crate::warning::{local_too_long, Warnings};

use super::comment::Comment;
use super::comment_strategy::local_comment::LocalComment;
use super::double_quote::DoubleQuote;
use super::folding_white_space::FoldingWhiteSpace;
use super::part_parser::PartParser;

/// `LocalPart::INVALID_TOKENS`: the token types not allowed in the local part.
pub const INVALID_TOKENS: [i32; 8] = [l::S_COMMA, l::S_CLOSEBRACKET, l::S_OPENBRACKET, l::S_GREATERTHAN, l::S_LOWERTHAN, l::S_COLON, l::S_SEMICOLON, l::INVALID];

/// LocalTooLong::LOCAL_PART_LENGTH
pub const LOCAL_PART_LENGTH: usize = 64;

/// `LocalPart` parser.
pub struct LocalPart<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
    local_part: String,
    /// IDLeftPart (id_left_part.rs): its parseComments() override
    pub(crate) id_left: bool,
}

impl<'a> LocalPart<'a> {
    /// `new LocalPart($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> LocalPart<'a> {
        LocalPart { part: PartParser::new(lexer), local_part: String::new(), id_left: false }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        self.part.lexer.clear_recorded();
        self.part.lexer.start_recording();

        while !self.part.lexer.current.is_a(&[l::S_AT]) && !self.part.lexer.current.is_a(&[l::S_EMPTY]) {
            if self.has_dot_at_start() {
                return EmailResult::invalid(dot_at_start::new(), &self.part.lexer.current.value);
            }

            if self.part.lexer.current.is_a(&[l::S_DQUOTE]) {
                let dquote_parsing_result = self.parse_double_quote();

                //Invalid double quote parsing
                if dquote_parsing_result.is_invalid() {
                    return dquote_parsing_result;
                }
            }

            if self.part.lexer.current.is_a(&[l::S_OPENPARENTHESIS]) || self.part.lexer.current.is_a(&[l::S_CLOSEPARENTHESIS]) {
                let comments_result = self.parse_comments();

                //Invalid comment parsing
                if comments_result.is_invalid() {
                    return comments_result;
                }
            }

            if self.part.lexer.current.is_a(&[l::S_DOT]) && self.part.lexer.is_next_token(l::S_DOT) {
                return EmailResult::invalid(consecutive_dot::new(), &self.part.lexer.current.value);
            }

            if self.part.lexer.current.is_a(&[l::S_DOT]) && self.part.lexer.is_next_token(l::S_AT) {
                return EmailResult::invalid(dot_at_end::new(), &self.part.lexer.current.value);
            }

            let result_escaping = self.validate_escaping();
            if result_escaping.is_invalid() {
                return result_escaping;
            }

            let result_token = self.validate_tokens(false);
            if result_token.is_invalid() {
                return result_token;
            }

            let result_fws = self.parse_local_fws();
            if result_fws.is_invalid() {
                return result_fws;
            }

            self.part.lexer.move_next();
        }

        self.part.lexer.stop_recording();
        self.local_part = self.part.lexer.get_accumulated_values().trim_end_matches('@').to_string();
        if self.local_part.len() > LOCAL_PART_LENGTH {
            self.part.warnings.set(local_too_long::CODE, local_too_long::new());
        }

        EmailResult::valid()
    }

    /// validateTokens($hasComments)
    fn validate_tokens(&self, _has_comments: bool) -> EmailResult {
        if INVALID_TOKENS.contains(&self.part.lexer.current.type_) {
            return EmailResult::invalid(expecting_atext::new("Invalid token found"), &self.part.lexer.current.value);
        }
        EmailResult::valid()
    }

    /// localPart()
    pub fn local_part(&self) -> &str {
        &self.local_part
    }

    /// parseLocalFWS(): the warnings only of valid folding white space
    fn parse_local_fws(&mut self) -> EmailResult {
        let mut folding_ws = FoldingWhiteSpace::new(self.part.lexer);
        let result_fws = folding_ws.parse();
        if result_fws.is_valid() {
            let w = folding_ws.get_warnings().clone();
            self.part.warnings = Warnings::spread(&self.part.warnings, &w);
        }
        result_fws
    }

    /// hasDotAtStart()
    fn has_dot_at_start(&self) -> bool {
        self.part.lexer.current.is_a(&[l::S_DOT]) && self.part.lexer.get_previous().is_a(&[l::S_EMPTY])
    }

    /// parseDoubleQuote()
    fn parse_double_quote(&mut self) -> EmailResult {
        let mut dquote_parser = DoubleQuote::new(self.part.lexer);
        let parse_again = dquote_parser.parse();
        let w = dquote_parser.get_warnings().clone();
        self.part.warnings = Warnings::spread(&self.part.warnings, &w);
        parse_again
    }

    /// parseComments()
    fn parse_comments(&mut self) -> EmailResult {
        if self.id_left {
            return super::id_left_part::parse_comments(self);
        }
        let mut comment_parser = Comment::new(self.part.lexer, Box::new(LocalComment::default()));
        let result = comment_parser.parse();
        let w = comment_parser.get_warnings().clone();
        self.part.warnings = Warnings::spread(&self.part.warnings, &w);
        result
    }

    /// validateEscaping()
    fn validate_escaping(&self) -> EmailResult {
        //Backslash found
        if !self.part.lexer.current.is_a(&[l::S_BACKSLASH]) {
            return EmailResult::valid();
        }

        if self.part.lexer.is_next_token(l::GENERIC) {
            return EmailResult::invalid(expecting_atext::new("Found ATOM after escaping"), &self.part.lexer.current.value);
        }

        EmailResult::valid()
    }
}
