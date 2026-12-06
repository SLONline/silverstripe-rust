//! `Egulias\EmailValidator\Parser\CommentStrategy\CommentStrategy`

use crate::email_lexer::EmailLexer;
use crate::result::EmailResult;
use crate::warning::Warnings;

/// `CommentStrategy`: when a comment ends and what is checked after it.
pub trait CommentStrategy {
    /// Return "true" to continue, "false" to exit
    fn exit_condition(&self, lexer: &EmailLexer, opened_parenthesis: i32) -> bool;
    /// endOfLoopValidations($lexer)
    fn end_of_loop_validations(&mut self, lexer: &EmailLexer) -> EmailResult;
    /// getWarnings()
    fn get_warnings(&self) -> Warnings;
}
