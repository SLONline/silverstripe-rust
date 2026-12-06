//! `Egulias\EmailValidator\Parser\CommentStrategy\LocalComment`

use super::comment_strategy::CommentStrategy;
use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::expecting_atext;
use crate::result::EmailResult;
use crate::warning::{cfws_near_at, Warnings};

/// `LocalComment`: the strategy of a comment in the local part.
#[derive(Default)]
pub struct LocalComment {
    warnings: Warnings,
}

impl CommentStrategy for LocalComment {
    fn exit_condition(&self, lexer: &EmailLexer, _opened_parenthesis: i32) -> bool {
        !lexer.is_next_token(l::S_AT)
    }

    fn end_of_loop_validations(&mut self, lexer: &EmailLexer) -> EmailResult {
        if !lexer.is_next_token(l::S_AT) {
            return EmailResult::invalid(expecting_atext::new("ATEX is not expected after closing comments"), &lexer.current.value);
        }
        self.warnings.set(cfws_near_at::CODE, cfws_near_at::new());
        EmailResult::valid()
    }

    fn get_warnings(&self) -> Warnings {
        self.warnings.clone()
    }
}
