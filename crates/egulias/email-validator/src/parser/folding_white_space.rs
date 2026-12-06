//! `Egulias\EmailValidator\Parser\FoldingWhiteSpace` – folding white space (CFWS) at the current token.

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{atext_after_cfws, cr_no_lf, crlf_at_the_end, crlfx2, expecting_ctext};
use crate::result::EmailResult;
use crate::warning::{cfws_near_at, cfws_with_fws, Warnings};

use super::part_parser::{escaped, PartParser};

/// `FoldingWhiteSpace::FWS_TYPES`: the token types of folding white space.
pub const FWS_TYPES: [i32; 5] = [l::S_SP, l::S_HTAB, l::S_CR, l::S_LF, l::CRLF];

/// `FoldingWhiteSpace` parser.
pub struct FoldingWhiteSpace<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
}

impl<'a> FoldingWhiteSpace<'a> {
    /// `new FoldingWhiteSpace($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> FoldingWhiteSpace<'a> {
        FoldingWhiteSpace { part: PartParser::new(lexer) }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        if !self.is_fws() {
            return EmailResult::valid();
        }

        let lexer = &*self.part.lexer;
        let previous = lexer.get_previous().clone();

        let result_crlf = self.check_crlf_in_fws();
        if result_crlf.is_invalid() {
            return result_crlf;
        }

        if lexer.current.is_a(&[l::S_CR]) {
            return EmailResult::invalid(cr_no_lf::new(), &lexer.current.value);
        }

        if lexer.is_next_token(l::GENERIC) && !previous.is_a(&[l::S_AT]) {
            return EmailResult::invalid(atext_after_cfws::new(), &lexer.current.value);
        }

        if lexer.current.is_a(&[l::S_LF]) || lexer.current.is_a(&[l::C_NUL]) {
            return EmailResult::invalid(expecting_ctext::new(), &lexer.current.value);
        }

        if lexer.is_next_token(l::S_AT) || previous.is_a(&[l::S_AT]) {
            self.part.warnings.set(cfws_near_at::CODE, cfws_near_at::new());
        } else {
            self.part.warnings.set(cfws_with_fws::CODE, cfws_with_fws::new());
        }

        EmailResult::valid()
    }

    /// checkCRLFInFWS()
    fn check_crlf_in_fws(&self) -> EmailResult {
        let lexer = &*self.part.lexer;
        if !lexer.current.is_a(&[l::CRLF]) {
            return EmailResult::valid();
        }

        if !lexer.is_next_token_any(&[l::S_SP, l::S_HTAB]) {
            return EmailResult::invalid(crlfx2::new(), &lexer.current.value);
        }

        //this has no coverage. Condition is repeated from above one
        if !lexer.is_next_token_any(&[l::S_SP, l::S_HTAB]) {
            return EmailResult::invalid(crlf_at_the_end::new(), &lexer.current.value);
        }

        EmailResult::valid()
    }

    /// isFWS()
    fn is_fws(&self) -> bool {
        if escaped(self.part.lexer) {
            return false;
        }
        FWS_TYPES.contains(&self.part.lexer.current.type_)
    }
}
