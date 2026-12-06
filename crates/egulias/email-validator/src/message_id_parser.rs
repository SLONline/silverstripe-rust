//! `Egulias\EmailValidator\MessageIDParser` – the left and the right part of a Message-ID (RFC 5322 msg-id).

use crate::email_lexer::EmailLexer;
use crate::parser::id_right_part;
use crate::parser::id_left_part;
use crate::result::reason::no_local_part;
use crate::result::EmailResult;
use crate::warning::{email_too_long, Warnings};

/// `MessageIDParser::EMAILID_MAX_LENGTH`.
pub const EMAILID_MAX_LENGTH: usize = 254;

/// `MessageIDParser`.
pub struct MessageIDParser<'a> {
    warnings: Warnings,
    lexer: &'a mut EmailLexer,
    id_right: String,
    id_left: String,
}

impl<'a> MessageIDParser<'a> {
    /// `new MessageIDParser($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> MessageIDParser<'a> {
        MessageIDParser { warnings: Warnings::new(), lexer, id_right: String::new(), id_left: String::new() }
    }

    /// parse($str)
    pub fn parse(&mut self, str: &str) -> EmailResult {
        let result = crate::parser_base::parse(self, str);

        let (local, domain) = (self.id_left.clone(), self.id_right.clone());
        self.add_long_email_warning(&local, &domain);

        result
    }

    /// processIDLeft()
    fn process_id_left(&mut self) -> EmailResult {
        let mut local_part_parser = id_left_part::new(self.lexer);
        let local_part_result = local_part_parser.parse();
        self.id_left = local_part_parser.local_part().to_string();
        let w = local_part_parser.get_warnings().clone();
        self.warnings = Warnings::spread(&w, &self.warnings);

        local_part_result
    }

    /// processIDRight()
    fn process_id_right(&mut self) -> EmailResult {
        let mut domain_part_parser = id_right_part::new(self.lexer);
        let domain_part_result = domain_part_parser.parse();
        self.id_right = domain_part_parser.domain_part().to_string();
        let w = domain_part_parser.get_warnings().clone();
        self.warnings = Warnings::spread(&w, &self.warnings);

        domain_part_result
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.warnings
    }

    /// getRightPart()
    pub fn get_right_part(&self) -> &str {
        &self.id_right
    }

    /// getLeftPart()
    pub fn get_left_part(&self) -> &str {
        &self.id_left
    }

    /// addLongEmailWarning($localPart, $parsedDomainPart)
    fn add_long_email_warning(&mut self, local_part: &str, parsed_domain_part: &str) {
        if local_part.len() + 1 + parsed_domain_part.len() > EMAILID_MAX_LENGTH {
            self.warnings.set(email_too_long::CODE, email_too_long::new());
        }
    }
}

impl crate::parser_base::ParserParts for MessageIDParser<'_> {
    /// preLeftParsing()
    fn pre_left_parsing(&mut self) -> EmailResult {
        if !crate::parser_base::has_at_token(self.lexer) {
            return EmailResult::invalid(no_local_part::new(), &self.lexer.current.value);
        }
        EmailResult::valid()
    }

    /// parseLeftFromAt()
    fn parse_left_from_at(&mut self) -> EmailResult {
        self.process_id_left()
    }

    /// parseRightFromAt()
    fn parse_right_from_at(&mut self) -> EmailResult {
        self.process_id_right()
    }

    fn lexer(&mut self) -> &mut EmailLexer {
        self.lexer
    }
}
