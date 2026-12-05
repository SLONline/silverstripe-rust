//! `Egulias\EmailValidator\Parser\IDLeftPart` – the LocalPart of a Message-ID: no comments allowed

use super::local_part::LocalPart;
use crate::email_lexer::EmailLexer;
use crate::result::reason::comments_in_id_right;
use crate::result::EmailResult;

/// new IDLeftPart($lexer)
pub fn new(lexer: &mut EmailLexer) -> LocalPart<'_> {
    let mut part = LocalPart::new(lexer);
    part.id_left = true;
    part
}

/// parseComments(): always CommentsInIDRight
pub(crate) fn parse_comments(part: &mut LocalPart) -> EmailResult {
    EmailResult::invalid(comments_in_id_right::new(), &part.part.lexer.current.value)
}
