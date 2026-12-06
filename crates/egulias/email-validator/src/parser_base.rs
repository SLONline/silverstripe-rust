//! `Egulias\EmailValidator\Parser` – scan the input, then the pre-checks, the left and the right of
//! the `@` (the parts come from the concrete parser: [`ParserParts`]).

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::expecting_atext;
use crate::result::EmailResult;

/// The abstract methods
pub trait ParserParts {
    /// parseRightFromAt()
    fn parse_right_from_at(&mut self) -> EmailResult;
    /// parseLeftFromAt()
    fn parse_left_from_at(&mut self) -> EmailResult;
    /// preLeftParsing()
    fn pre_left_parsing(&mut self) -> EmailResult;
    /// The lexer the parser reads.
    fn lexer(&mut self) -> &mut EmailLexer;
}

/// parse($str)
pub fn parse(parser: &mut dyn ParserParts, str: &str) -> EmailResult {
    parser.lexer().set_input(str);

    if parser.lexer().has_invalid_tokens() {
        let current = parser.lexer().current.value.clone();
        return EmailResult::invalid(expecting_atext::new("Invalid tokens found"), &current);
    }

    let pre_parsing_result = parser.pre_left_parsing();
    if pre_parsing_result.is_invalid() {
        return pre_parsing_result;
    }

    let local_part_result = parser.parse_left_from_at();

    if local_part_result.is_invalid() {
        return local_part_result;
    }

    let domain_part_result = parser.parse_right_from_at();

    if domain_part_result.is_invalid() {
        return domain_part_result;
    }

    EmailResult::valid()
}

/// hasAtToken(): the first token is not an `@`
pub fn has_at_token(lexer: &mut EmailLexer) -> bool {
    lexer.move_next();
    lexer.move_next();

    !lexer.current.is_a(&[l::S_AT])
}
