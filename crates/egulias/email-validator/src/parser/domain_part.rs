//! `Egulias\EmailValidator\Parser\DomainPart` – the part after the `@`: labels, comments and a
//! domain literal.

use lexer::Token;

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{
    char_not_allowed, consecutive_at, crlf_at_the_end, domain_hyphened, domain_too_long, dot_at_end, dot_at_start, expecting_atext,
    expecting_domain_literal_close, label_too_long, no_domain_part,
};
use crate::result::EmailResult;
use crate::warning::{deprecated_comment, tld, Warnings};

use super::comment::Comment;
use super::comment_strategy::domain_comment::DomainComment;
use super::domain_literal::DomainLiteral as DomainLiteralParser;
use super::part_parser::PartParser;

/// `DomainPart::DOMAIN_MAX_LENGTH`.
pub const DOMAIN_MAX_LENGTH: usize = 253;
/// `DomainPart::LABEL_MAX_LENGTH`.
pub const LABEL_MAX_LENGTH: usize = 63;

/// `DomainPart` parser.
pub struct DomainPart<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
    domain_part: String,
    label: String,
    /// IDRightPart (id_right_part.rs): its validateTokens() override
    pub(crate) id_right: bool,
}

impl<'a> DomainPart<'a> {
    /// `new DomainPart($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> DomainPart<'a> {
        DomainPart { part: PartParser::new(lexer), domain_part: String::new(), label: String::new(), id_right: false }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        self.part.lexer.clear_recorded();
        self.part.lexer.start_recording();

        self.part.lexer.move_next();

        let domain_checks = self.perform_domain_start_checks();
        if domain_checks.is_invalid() {
            return domain_checks;
        }

        if self.part.lexer.current.is_a(&[l::S_AT]) {
            return EmailResult::invalid(consecutive_at::new(), &self.part.lexer.current.value);
        }

        let result = self.do_parse_domain_part();
        if result.is_invalid() {
            return result;
        }

        let end = self.check_end_of_domain();
        if end.is_invalid() {
            return end;
        }

        self.part.lexer.stop_recording();
        self.domain_part = self.part.lexer.get_accumulated_values().to_string();

        let length = self.domain_part.len();
        if length > DOMAIN_MAX_LENGTH {
            return EmailResult::invalid(domain_too_long::new(), &self.part.lexer.current.value);
        }

        EmailResult::valid()
    }

    /// checkEndOfDomain()
    fn check_end_of_domain(&self) -> EmailResult {
        let prev = self.part.lexer.get_previous();
        if prev.is_a(&[l::S_DOT]) {
            return EmailResult::invalid(dot_at_end::new(), &self.part.lexer.current.value);
        }
        if prev.is_a(&[l::S_HYPHEN]) {
            return EmailResult::invalid(domain_hyphened::new("Hypen found at the end of the domain"), &prev.value);
        }

        if self.part.lexer.current.is_a(&[l::S_SP]) {
            return EmailResult::invalid(crlf_at_the_end::new(), &prev.value);
        }
        EmailResult::valid()
    }

    /// performDomainStartChecks()
    fn perform_domain_start_checks(&mut self) -> EmailResult {
        let invalid_tokens = self.check_invalid_tokens_after_at();
        if invalid_tokens.is_invalid() {
            return invalid_tokens;
        }

        let missing_domain = self.check_empty_domain();
        if missing_domain.is_invalid() {
            return missing_domain;
        }

        if self.part.lexer.current.is_a(&[l::S_OPENPARENTHESIS]) {
            self.part.warnings.set(deprecated_comment::CODE, deprecated_comment::new());
        }
        EmailResult::valid()
    }

    /// checkEmptyDomain()
    fn check_empty_domain(&self) -> EmailResult {
        let lexer = &*self.part.lexer;
        let there_is_no_domain = lexer.current.is_a(&[l::S_EMPTY]) || (lexer.current.is_a(&[l::S_SP]) && !lexer.is_next_token(l::GENERIC));

        if there_is_no_domain {
            return EmailResult::invalid(no_domain_part::new(), &lexer.current.value);
        }

        EmailResult::valid()
    }

    /// checkInvalidTokensAfterAT()
    fn check_invalid_tokens_after_at(&self) -> EmailResult {
        let lexer = &*self.part.lexer;
        if lexer.current.is_a(&[l::S_DOT]) {
            return EmailResult::invalid(dot_at_start::new(), &lexer.current.value);
        }
        if lexer.current.is_a(&[l::S_HYPHEN]) {
            return EmailResult::invalid(domain_hyphened::new("After AT"), &lexer.current.value);
        }
        EmailResult::valid()
    }

    /// parseComments()
    fn parse_comments(&mut self) -> EmailResult {
        let mut comment_parser = Comment::new(self.part.lexer, Box::new(DomainComment));
        let result = comment_parser.parse();
        let w = comment_parser.get_warnings().clone();
        self.part.warnings = Warnings::spread(&self.part.warnings, &w);
        result
    }

    /// doParseDomainPart()
    fn do_parse_domain_part(&mut self) -> EmailResult {
        let mut tld_missing = true;
        let mut has_comments = false;
        let mut domain = String::new();
        loop {
            let prev = self.part.lexer.get_previous().clone();

            let not_allowed_chars = Self::check_not_allowed_chars(&self.part.lexer.current);
            if not_allowed_chars.is_invalid() {
                return not_allowed_chars;
            }

            if self.part.lexer.current.is_a(&[l::S_OPENPARENTHESIS]) || self.part.lexer.current.is_a(&[l::S_CLOSEPARENTHESIS]) {
                has_comments = true;
                let comments_result = self.parse_comments();

                //Invalid comment parsing
                if comments_result.is_invalid() {
                    return comments_result;
                }
            }

            let dots_result = self.part.check_consecutive_dots();
            if dots_result.is_invalid() {
                return dots_result;
            }

            if self.part.lexer.current.is_a(&[l::S_OPENBRACKET]) {
                let literal_result = self.parse_domain_literal();

                self.add_tld_warnings(tld_missing);
                if literal_result.is_invalid() {
                    return literal_result;
                }

                self.part.lexer.move_next();
                if !self.part.lexer.current.is_a(&[l::S_EMPTY]) {
                    return EmailResult::invalid(expecting_atext::new("Unexpected data after domain literal"), &self.part.lexer.current.value);
                }
                return literal_result;
            }

            let label_check = self.check_label_length(false);
            if label_check.is_invalid() {
                return label_check;
            }

            let fws_result = self.part.parse_fws();
            if fws_result.is_invalid() {
                return fws_result;
            }

            domain.push_str(&self.part.lexer.current.value);

            if self.part.lexer.current.is_a(&[l::S_DOT]) && self.part.lexer.is_next_token(l::GENERIC) {
                tld_missing = false;
            }

            let exceptions_result = self.check_domain_part_exceptions(&prev, has_comments);
            if exceptions_result.is_invalid() {
                return exceptions_result;
            }
            self.part.lexer.move_next();
            if self.part.lexer.current.is_a(&[l::S_EMPTY]) {
                break;
            }
        }

        let label_check = self.check_label_length(true);
        if label_check.is_invalid() {
            return label_check;
        }
        self.add_tld_warnings(tld_missing);

        self.domain_part = domain;
        EmailResult::valid()
    }

    /// checkNotAllowedChars($token)
    fn check_not_allowed_chars(token: &Token) -> EmailResult {
        if token.is_a(&[l::S_BACKSLASH, l::S_SLASH]) {
            return EmailResult::invalid(char_not_allowed::new(), &token.value);
        }
        EmailResult::valid()
    }

    /// parseDomainLiteral()
    fn parse_domain_literal(&mut self) -> EmailResult {
        if self.part.lexer.find(l::S_CLOSEBRACKET).is_err() {
            return EmailResult::invalid(expecting_domain_literal_close::new(), &self.part.lexer.current.value);
        }

        let mut domain_literal_parser = DomainLiteralParser::new(self.part.lexer);
        let result = domain_literal_parser.parse();
        let w = domain_literal_parser.get_warnings().clone();
        self.part.warnings = Warnings::spread(&self.part.warnings, &w);
        result
    }

    /// checkDomainPartExceptions($prev, $hasComments)
    fn check_domain_part_exceptions(&self, prev: &Token, has_comments: bool) -> EmailResult {
        let lexer = &*self.part.lexer;
        if lexer.current.is_a(&[l::S_OPENBRACKET]) && prev.type_ != l::S_AT {
            return EmailResult::invalid(expecting_atext::new("OPENBRACKET not after AT"), &lexer.current.value);
        }

        if lexer.current.is_a(&[l::S_HYPHEN]) && lexer.is_next_token(l::S_DOT) {
            return EmailResult::invalid(domain_hyphened::new("Hypen found near DOT"), &lexer.current.value);
        }

        if lexer.current.is_a(&[l::S_BACKSLASH]) && lexer.is_next_token(l::GENERIC) {
            return EmailResult::invalid(expecting_atext::new("Escaping following \"ATOM\""), &lexer.current.value);
        }

        self.validate_tokens(has_comments)
    }

    /// validateTokens($hasComments)
    fn validate_tokens(&self, has_comments: bool) -> EmailResult {
        if self.id_right {
            return super::id_right_part::validate_tokens(self, has_comments);
        }
        let mut valid_domain_tokens = vec![l::GENERIC, l::S_HYPHEN, l::S_DOT];

        if has_comments {
            valid_domain_tokens.push(l::S_OPENPARENTHESIS);
            valid_domain_tokens.push(l::S_CLOSEPARENTHESIS);
        }

        let current = &self.part.lexer.current;
        if !valid_domain_tokens.contains(&current.type_) {
            return EmailResult::invalid(expecting_atext::new(&format!("Invalid token in domain: {}", current.value)), &current.value);
        }

        EmailResult::valid()
    }

    /// checkLabelLength($isEndOfDomain)
    fn check_label_length(&mut self, is_end_of_domain: bool) -> EmailResult {
        if self.part.lexer.current.is_a(&[l::S_DOT]) || is_end_of_domain {
            if Self::is_label_too_long(&self.label) {
                return EmailResult::invalid(label_too_long::new(), &self.part.lexer.current.value);
            }
            self.label.clear();
        }
        self.label.push_str(&self.part.lexer.current.value);
        EmailResult::valid()
    }

    /// isLabelTooLong($label): an internationalised label by the length of its IDNA ASCII form
    /// (`idn_to_ascii(…, IDNA_DEFAULT, INTL_IDNA_VARIANT_UTS46)` and IDNA_ERROR_LABEL_TOO_LONG)
    fn is_label_too_long(label: &str) -> bool {
        if !label.is_ascii() {
            return idna_label_too_long(label);
        }
        label.len() > LABEL_MAX_LENGTH
    }

    /// addTLDWarnings($isTLDMissing)
    fn add_tld_warnings(&mut self, is_tld_missing: bool) {
        if is_tld_missing {
            self.part.warnings.set(tld::CODE, tld::new());
        }
    }

    /// domainPart()
    pub fn domain_part(&self) -> &str {
        &self.domain_part
    }
}

/// `idn_to_ascii($label, IDNA_DEFAULT, INTL_IDNA_VARIANT_UTS46, $idnaInfo)`: IDNA_ERROR_LABEL_TOO_LONG
fn idna_label_too_long(label: &str) -> bool {
    crate::idn::name_to_ascii(label).1 & crate::idn::IDNA_ERROR_LABEL_TOO_LONG != 0
}
