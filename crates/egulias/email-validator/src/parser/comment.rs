//! `Egulias\EmailValidator\Parser\Comment` – a parenthesised comment, ended as the strategy (local
//! part or domain part) says.

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{un_opened_comment, unclosed_comment};
use crate::result::EmailResult;
use crate::warning::{comment as warning_comment, quoted_part, Warnings};

use super::comment_strategy::CommentStrategy;
use super::part_parser::PartParser;

/// `Comment` parser.
pub struct Comment<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
    opened_parenthesis: i32,
    comment_strategy: Box<dyn CommentStrategy>,
}

impl<'a> Comment<'a> {
    /// `new Comment($lexer, $commentStrategy)`.
    pub fn new(lexer: &'a mut EmailLexer, comment_strategy: Box<dyn CommentStrategy>) -> Comment<'a> {
        Comment { part: PartParser::new(lexer), opened_parenthesis: 0, comment_strategy }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        if self.part.lexer.current.is_a(&[l::S_OPENPARENTHESIS]) {
            self.opened_parenthesis += 1;
            if self.no_closing_parenthesis() {
                return EmailResult::invalid(unclosed_comment::new(), &self.part.lexer.current.value);
            }
        }

        if self.part.lexer.current.is_a(&[l::S_CLOSEPARENTHESIS]) {
            return EmailResult::invalid(un_opened_comment::new(), &self.part.lexer.current.value);
        }

        self.part.warnings.set(warning_comment::CODE, warning_comment::new());

        let mut more_tokens = true;
        while self.comment_strategy.exit_condition(self.part.lexer, self.opened_parenthesis) && more_tokens {
            if self.part.lexer.is_next_token(l::S_OPENPARENTHESIS) {
                self.opened_parenthesis += 1;
            }
            self.warn_escaping();
            if self.part.lexer.is_next_token(l::S_CLOSEPARENTHESIS) {
                self.opened_parenthesis -= 1;
            }
            more_tokens = self.part.lexer.move_next();
        }

        if self.opened_parenthesis >= 1 {
            return EmailResult::invalid(unclosed_comment::new(), &self.part.lexer.current.value);
        }
        if self.opened_parenthesis < 0 {
            return EmailResult::invalid(un_opened_comment::new(), &self.part.lexer.current.value);
        }

        let final_validations = self.comment_strategy.end_of_loop_validations(self.part.lexer);

        let w = self.comment_strategy.get_warnings();
        self.part.warnings = Warnings::spread(&self.part.warnings, &w);

        final_validations
    }

    /// warnEscaping()
    fn warn_escaping(&mut self) {
        //Backslash found
        if !self.part.lexer.current.is_a(&[l::S_BACKSLASH]) {
            return;
        }

        if !self.part.lexer.is_next_token_any(&[l::S_SP, l::S_HTAB, l::C_DEL]) {
            return;
        }

        let prev = self.part.lexer.get_previous().type_.to_string();
        let cur = self.part.lexer.current.type_.to_string();
        self.part.warnings.set(quoted_part::CODE, quoted_part::new(&prev, &cur));
    }

    /// noClosingParenthesis()
    fn no_closing_parenthesis(&self) -> bool {
        self.part.lexer.find(l::S_CLOSEPARENTHESIS).is_err()
    }
}
