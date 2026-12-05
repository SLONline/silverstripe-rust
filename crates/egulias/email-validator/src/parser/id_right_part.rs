//! `Egulias\EmailValidator\Parser\IDRightPart` – the DomainPart of a Message-ID: only quotes, backticks,
//! `;`, `<` and `>` are invalid tokens

use super::domain_part::DomainPart;
use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::expecting_atext;
use crate::result::EmailResult;

/// new IDRightPart($lexer)
pub fn new(lexer: &mut EmailLexer) -> DomainPart<'_> {
    let mut part = DomainPart::new(lexer);
    part.id_right = true;
    part
}

/// validateTokens($hasComments)
pub(crate) fn validate_tokens(part: &DomainPart, _has_comments: bool) -> EmailResult {
    let invalid_domain_tokens = [l::S_DQUOTE, l::S_SQUOTE, l::S_BACKTICK, l::S_SEMICOLON, l::S_GREATERTHAN, l::S_LOWERTHAN];
    let current = &part.part.lexer.current;
    if invalid_domain_tokens.contains(&current.type_) {
        return EmailResult::invalid(expecting_atext::new(&format!("Invalid token in domain: {}", current.value)), &current.value);
    }
    EmailResult::valid()
}
