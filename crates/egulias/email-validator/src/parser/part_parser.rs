//! `Egulias\EmailValidator\Parser\PartParser` – the lexer and warnings every part parser has, with
//! the checks they share.

use crate::email_lexer::{self, EmailLexer};
use crate::result::reason::consecutive_dot;
use crate::result::EmailResult;
use crate::warning::Warnings;

use super::folding_white_space::FoldingWhiteSpace;

/// `PartParser`: the base of the part parsers.
pub struct PartParser<'a> {
    /// `$warnings`.
    pub warnings: Warnings,
    /// `$lexer`.
    pub lexer: &'a mut EmailLexer,
}

impl<'a> PartParser<'a> {
    /// `new PartParser($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> PartParser<'a> {
        PartParser { warnings: Warnings::new(), lexer }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.warnings
    }

    /// parseFWS()
    pub fn parse_fws(&mut self) -> EmailResult {
        let mut folding_ws = FoldingWhiteSpace::new(self.lexer);
        let result_fws = folding_ws.parse();
        let w = folding_ws.get_warnings().clone();
        self.warnings = Warnings::spread(&self.warnings, &w);
        result_fws
    }

    /// checkConsecutiveDots()
    pub fn check_consecutive_dots(&self) -> EmailResult {
        if self.lexer.current.is_a(&[email_lexer::S_DOT]) && self.lexer.is_next_token(email_lexer::S_DOT) {
            return EmailResult::invalid(consecutive_dot::new(), &self.lexer.current.value);
        }
        EmailResult::valid()
    }

    /// escaped()
    pub fn escaped(&self) -> bool {
        escaped(self.lexer)
    }
}

/// escaped(): the previous token is a backslash and the current one is not GENERIC
pub fn escaped(lexer: &EmailLexer) -> bool {
    let previous = lexer.get_previous();
    previous.is_a(&[email_lexer::S_BACKSLASH]) && !lexer.current.is_a(&[email_lexer::GENERIC])
}
