//! `Egulias\EmailValidator\Parser\DoubleQuote` – a quoted string in the local part.

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{expecting_atext, unclosed_quoted_string};
use crate::result::EmailResult;
use crate::warning::{cfws_with_fws, quoted_string, Warnings};

use super::part_parser::PartParser;

/// `DoubleQuote` parser.
pub struct DoubleQuote<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
}

impl<'a> DoubleQuote<'a> {
    /// `new DoubleQuote($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> DoubleQuote<'a> {
        DoubleQuote { part: PartParser::new(lexer) }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        let valid_quoted_string = self.check_dquote();
        if valid_quoted_string.is_invalid() {
            return valid_quoted_string;
        }

        let special = [l::S_CR, l::S_HTAB, l::S_LF];
        let invalid = [l::C_NUL, l::S_HTAB, l::S_CR, l::S_LF];

        let mut set_specials_warning = true;

        self.part.lexer.move_next();

        while !self.part.lexer.current.is_a(&[l::S_DQUOTE]) && !self.part.lexer.current.is_a(&[l::S_EMPTY]) {
            if special.contains(&self.part.lexer.current.type_) && set_specials_warning {
                self.part.warnings.set(cfws_with_fws::CODE, cfws_with_fws::new());
                set_specials_warning = false;
            }
            if self.part.lexer.current.is_a(&[l::S_BACKSLASH]) && self.part.lexer.is_next_token(l::S_DQUOTE) {
                self.part.lexer.move_next();
            }

            self.part.lexer.move_next();

            if !self.part.escaped() && invalid.contains(&self.part.lexer.current.type_) {
                return EmailResult::invalid(expecting_atext::new("Expecting ATEXT between DQUOTE"), &self.part.lexer.current.value);
            }
        }

        let prev = self.part.lexer.get_previous().clone();

        if prev.is_a(&[l::S_BACKSLASH]) {
            let valid_quoted_string = self.check_dquote();
            if valid_quoted_string.is_invalid() {
                return valid_quoted_string;
            }
        }

        if !self.part.lexer.is_next_token(l::S_AT) && !prev.is_a(&[l::S_BACKSLASH]) {
            return EmailResult::invalid(expecting_atext::new("Expecting ATEXT between DQUOTE"), &self.part.lexer.current.value);
        }

        EmailResult::valid()
    }

    /// checkDQUOTE()
    fn check_dquote(&mut self) -> EmailResult {
        let previous = self.part.lexer.get_previous().clone();

        if self.part.lexer.is_next_token(l::GENERIC) && previous.is_a(&[l::GENERIC]) {
            let description = "https://tools.ietf.org/html/rfc5322#section-3.2.4 - quoted string should be a unit";
            return EmailResult::invalid(expecting_atext::new(description), &self.part.lexer.current.value);
        }

        if self.part.lexer.find(l::S_DQUOTE).is_err() {
            return EmailResult::invalid(unclosed_quoted_string::new(), &self.part.lexer.current.value);
        }
        let current = self.part.lexer.current.value.clone();
        self.part.warnings.set(quoted_string::CODE, quoted_string::new(&previous.value, &current));

        EmailResult::valid()
    }
}
