//! `Egulias\EmailValidator\Parser\DomainLiteral` – a `[…]` domain literal (IPv4, IPv6 or other).

use crate::email_lexer::{self as l, EmailLexer};
use crate::result::reason::{cr_no_lf, expecting_dtext, unusual_elements};
use crate::result::EmailResult;
use crate::warning::{
    address_literal, cfws_with_fws, domain_literal as warning_domain_literal, ipv6_bad_char, ipv6_colon_end, ipv6_colon_start, ipv6_deprecated, ipv6_double_colon,
    ipv6_group_count, ipv6_max_groups, obsolete_dtext, Warnings,
};

use super::part_parser::PartParser;

/// `DomainLiteral::IPV4_REGEX`.
pub const IPV4_REGEX: &str = r"\b(?:(?:25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.){3}(?:25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)$";

/// `DomainLiteral::OBSOLETE_WARNINGS`: the tokens that make a domain literal obsolete.
pub const OBSOLETE_WARNINGS: [i32; 4] = [l::INVALID, l::C_DEL, l::S_LF, l::S_BACKSLASH];

/// `DomainLiteral` parser.
pub struct DomainLiteral<'a> {
    /// The PartParser this parser extends.
    pub part: PartParser<'a>,
}

fn ipv4_regex() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    // PCRE without /u: \b over ASCII word characters
    RE.get_or_init(|| regex::Regex::new(&format!("(?-u){IPV4_REGEX}")).unwrap())
}

impl<'a> DomainLiteral<'a> {
    /// `new DomainLiteral($lexer)`.
    pub fn new(lexer: &'a mut EmailLexer) -> DomainLiteral<'a> {
        DomainLiteral { part: PartParser::new(lexer) }
    }

    /// getWarnings()
    pub fn get_warnings(&self) -> &Warnings {
        &self.part.warnings
    }

    /// parse()
    pub fn parse(&mut self) -> EmailResult {
        self.add_tag_warnings();

        let mut ipv6_tag = false;
        let mut address_literal = String::new();

        loop {
            if self.part.lexer.current.is_a(&[l::C_NUL]) {
                return EmailResult::invalid(expecting_dtext::new(), &self.part.lexer.current.value);
            }

            self.add_obsolete_warnings();

            if self.part.lexer.is_next_token_any(&[l::S_OPENBRACKET, l::S_OPENBRACKET]) {
                return EmailResult::invalid(expecting_dtext::new(), &self.part.lexer.current.value);
            }

            if self.part.lexer.is_next_token_any(&[l::S_HTAB, l::S_SP, l::CRLF]) {
                self.part.warnings.set(cfws_with_fws::CODE, cfws_with_fws::new());
                self.part.parse_fws();
            }

            if self.part.lexer.is_next_token(l::S_CR) {
                return EmailResult::invalid(cr_no_lf::new(), &self.part.lexer.current.value);
            }

            if self.part.lexer.current.is_a(&[l::S_BACKSLASH]) {
                return EmailResult::invalid(unusual_elements::new(&self.part.lexer.current.value), &self.part.lexer.current.value);
            }
            if self.part.lexer.current.is_a(&[l::S_IPV6TAG]) {
                ipv6_tag = true;
            }

            if self.part.lexer.current.is_a(&[l::S_CLOSEBRACKET]) {
                break;
            }

            address_literal.push_str(&self.part.lexer.current.value);

            if !self.part.lexer.move_next() {
                break;
            }
        }

        //Encapsulate
        let address_literal = address_literal.replace('[', "");
        let is_address_literal_ipv4 = self.check_ipv4_tag(&address_literal);

        if !is_address_literal_ipv4 {
            return EmailResult::valid();
        }

        let address_literal = Self::convert_ipv4_to_ipv6(&address_literal);

        if !ipv6_tag {
            self.part.warnings.set(warning_domain_literal::CODE, warning_domain_literal::new());
            return EmailResult::valid();
        }

        self.part.warnings.set(address_literal::CODE, address_literal::new());

        self.check_ipv6_tag(&address_literal, 8);

        EmailResult::valid()
    }

    /// checkIPV6Tag($addressLiteral, $maxGroups)
    pub fn check_ipv6_tag(&mut self, address_literal: &str, max_groups: usize) {
        let mut max_groups = max_groups;
        let prev = self.part.lexer.get_previous();
        if prev.is_a(&[l::S_COLON]) {
            self.part.warnings.set(ipv6_colon_end::CODE, ipv6_colon_end::new());
        }

        // substr($addressLiteral, 5)
        let ipv6 = address_literal.get(5..).unwrap_or("");
        let matches_ip: Vec<&str> = ipv6.split(':').collect();
        let group_count = matches_ip.len();
        let colons = ipv6.find("::");

        static HEX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let hex = HEX.get_or_init(|| regex::Regex::new("^[0-9A-Fa-f]{0,4}$").unwrap());
        if matches_ip.iter().any(|g| !hex.is_match(g)) {
            self.part.warnings.set(ipv6_bad_char::CODE, ipv6_bad_char::new());
        }

        let Some(colons) = colons else {
            // We need exactly the right number of groups
            if group_count != max_groups {
                self.part.warnings.set(ipv6_group_count::CODE, ipv6_group_count::new());
            }
            return;
        };

        if Some(colons) != ipv6.rfind("::") {
            self.part.warnings.set(ipv6_double_colon::CODE, ipv6_double_colon::new());
            return;
        }

        if colons == 0 || Some(colons) == ipv6.len().checked_sub(2) {
            // RFC 4291 allows :: at the start or end of an address
            //with 7 other groups in addition
            max_groups += 1;
        }

        if group_count > max_groups {
            self.part.warnings.set(ipv6_max_groups::CODE, ipv6_max_groups::new());
        } else if group_count == max_groups {
            self.part.warnings.set(ipv6_deprecated::CODE, ipv6_deprecated::new());
        }
    }

    /// convertIPv4ToIPv6($addressLiteralIPv4)
    pub fn convert_ipv4_to_ipv6(address_literal_ipv4: &str) -> String {
        if let Some(m) = ipv4_regex().find(address_literal_ipv4) {
            let index = address_literal_ipv4.rfind(m.as_str()).unwrap_or(0);
            if index > 0 {
                return format!("{}0:0", &address_literal_ipv4[..index]);
            }
        }
        address_literal_ipv4.to_string()
    }

    /// checkIPV4Tag($addressLiteral)
    fn check_ipv4_tag(&mut self, address_literal: &str) -> bool {
        if let Some(m) = ipv4_regex().find(address_literal) {
            let index = address_literal.rfind(m.as_str());
            if index == Some(0) {
                self.part.warnings.set(address_literal::CODE, address_literal::new());
                return false;
            }
        }
        true
    }

    /// addObsoleteWarnings()
    fn add_obsolete_warnings(&mut self) {
        if OBSOLETE_WARNINGS.contains(&self.part.lexer.current.type_) {
            self.part.warnings.set(obsolete_dtext::CODE, obsolete_dtext::new());
        }
    }

    /// addTagWarnings()
    fn add_tag_warnings(&mut self) {
        if self.part.lexer.is_next_token(l::S_COLON) {
            self.part.warnings.set(ipv6_colon_start::CODE, ipv6_colon_start::new());
        }
        if self.part.lexer.is_next_token(l::S_IPV6TAG) {
            let mut lexer = self.part.lexer.clone();
            lexer.move_next();
            if lexer.is_next_token(l::S_DOUBLECOLON) {
                self.part.warnings.set(ipv6_colon_start::CODE, ipv6_colon_start::new());
            }
        }
    }
}
