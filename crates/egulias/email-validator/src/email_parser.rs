//! `Egulias\EmailValidator\EmailParser` – the local part and the domain part of an email.

use crate::email_lexer::EmailLexer;
use crate::parser::domain_part::DomainPart;
use crate::parser::local_part::LocalPart;
use crate::result::reason::no_local_part;
use crate::result::EmailResult;
use crate::warning::{email_too_long, Warnings};

/// `EmailParser::EMAIL_MAX_LENGTH`.
pub const EMAIL_MAX_LENGTH: usize = 254;

/// `EmailParser`.
pub struct EmailParser<'a> {
    warnings: Warnings,
    lexer: &'a mut EmailLexer,
    domain_part: String,
    local_part: String,
}

impl<'a> EmailParser<'a> {
    /// `new EmailParser($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> EmailParser<'a> {
        EmailParser { warnings: Warnings::new(), lexer, domain_part: String::new(), local_part: String::new() }
    }

    /// parse($str)
    pub fn parse(&mut self, str: &str) -> EmailResult {
        let result = crate::parser_base::parse(self, str);

        let (local, domain) = (self.local_part.clone(), self.domain_part.clone());
        self.add_long_email_warning(&local, &domain);

        result
    }

    /// processLocalPart()
    fn process_local_part(&mut self) -> EmailResult {
        let mut local_part_parser = LocalPart::new(self.lexer);
        let local_part_result = local_part_parser.parse();
        self.local_part = local_part_parser.local_part().to_string();
        let w = local_part_parser.get_warnings().clone();
        self.warnings = Warnings::spread(&w, &self.warnings);

        local_part_result
    }

    /// processDomainPart()
    fn process_domain_part(&mut self) -> EmailResult {
        let mut domain_part_parser = DomainPart::new(self.lexer);
        let domain_part_result = domain_part_parser.parse();
        self.domain_part = domain_part_parser.domain_part().to_string();
        let w = domain_part_parser.get_warnings().clone();
        self.warnings = Warnings::spread(&w, &self.warnings);

        domain_part_result
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.warnings
    }

    /// getDomainPart()
    pub fn get_domain_part(&self) -> &str {
        &self.domain_part
    }

    /// getLocalPart()
    pub fn get_local_part(&self) -> &str {
        &self.local_part
    }

    /// addLongEmailWarning($localPart, $parsedDomainPart)
    fn add_long_email_warning(&mut self, local_part: &str, parsed_domain_part: &str) {
        if local_part.len() + 1 + parsed_domain_part.len() > EMAIL_MAX_LENGTH {
            self.warnings.set(email_too_long::CODE, email_too_long::new());
        }
    }
}

impl crate::parser_base::ParserParts for EmailParser<'_> {
    /// preLeftParsing()
    fn pre_left_parsing(&mut self) -> EmailResult {
        if !crate::parser_base::has_at_token(self.lexer) {
            return EmailResult::invalid(no_local_part::new(), &self.lexer.current.value);
        }
        EmailResult::valid()
    }

    /// parseLeftFromAt()
    fn parse_left_from_at(&mut self) -> EmailResult {
        self.process_local_part()
    }

    /// parseRightFromAt()
    fn parse_right_from_at(&mut self) -> EmailResult {
        self.process_domain_part()
    }

    fn lexer(&mut self) -> &mut EmailLexer {
        self.lexer
    }
}
