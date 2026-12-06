//! `Egulias\EmailValidator\Parser\CommentStrategy\DomainComment`

use super::comment_strategy::CommentStrategy;
use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::expecting_atext;
use crate::result::EmailResult;
use crate::warning::Warnings;

/// `DomainComment`: the strategy of a comment in the domain part.
#[derive(Default)]
pub struct DomainComment;

impl CommentStrategy for DomainComment {
    fn exit_condition(&self, lexer: &EmailLexer, opened_parenthesis: i32) -> bool {
        !(opened_parenthesis == 0 && lexer.is_next_token(l::S_DOT))
    }

    fn end_of_loop_validations(&mut self, lexer: &EmailLexer) -> EmailResult {
        //test for end of string
        if !lexer.is_next_token(l::S_DOT) {
            return EmailResult::invalid(expecting_atext::new("DOT not found near CLOSEPARENTHESIS"), &lexer.current.value);
        }
        //add warning
        //Address is valid within the message but cannot be used unmodified for the envelope
        EmailResult::valid()
    }

    fn get_warnings(&self) -> Warnings {
        Warnings::new()
    }
}
