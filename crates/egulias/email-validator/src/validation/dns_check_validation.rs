//! `Egulias\EmailValidator\Validation\DNSCheckValidation` – the domain is not local or reserved and has
//! an A, AAAA or MX record (an MX record with a target).

use super::dns_get_record_wrapper::{DNSGetRecord, DNSGetRecordWrapper, DNS_A, DNS_AAAA, DNS_MX};
use super::dns_records::DnsRecord;
use super::email_validation::EmailValidation;
use crate::email_lexer::EmailLexer;
use crate::result::reason::{domain_accepts_no_mail, local_or_reserved_domain, no_dns_record, unable_to_get_dns_record};
use crate::result::InvalidEmail;
use crate::warning::{no_dnsmx_record, Warnings};
use crate::warning::Warning;

/// Reserved Top Level DNS Names (<https://tools.ietf.org/html/rfc2606#section-2>,
/// <https://tools.ietf.org/html/rfc6761#section-6>, <https://tools.ietf.org/html/rfc6762#appendix-G>)
pub const RESERVED_DNS_TOP_LEVEL_NAMES: [&str; 11] = ["test", "example", "invalid", "localhost", "local", "intranet", "internal", "private", "corp", "home", "lan"];

/// `DNSCheckValidation`.
pub struct DNSCheckValidation {
    warnings: Warnings,
    error: Option<InvalidEmail>,
    mx_records: Vec<DnsRecord>,
    dns_get_record: Box<dyn DNSGetRecord>,
}

impl Default for DNSCheckValidation {
    fn default() -> DNSCheckValidation {
        DNSCheckValidation::new(None)
    }
}

impl DNSCheckValidation {
    /// __construct($dnsGetRecord = null)
    pub fn new(dns_get_record: Option<Box<dyn DNSGetRecord>>) -> DNSCheckValidation {
        DNSCheckValidation {
            warnings: Warnings::new(),
            error: None,
            mx_records: vec![],
            dns_get_record: dns_get_record.unwrap_or_else(|| Box::new(DNSGetRecordWrapper)),
        }
    }

    /// checkDns($host): the domain and its parents up to the second level, the first with records wins
    fn check_dns(&mut self, host: &str) -> bool {
        // idn_to_ascii($host, IDNA_DEFAULT, INTL_IDNA_VARIANT_UTS46) (false → '')
        let host = crate::idn::idn_to_ascii(host).unwrap_or_default();
        let host = host.trim_end_matches('.');
        let mut host_parts: Vec<&str> = host.split('.').collect();
        let mut host = host_parts.pop().unwrap_or("").to_string();
        while let Some(part) = host_parts.pop() {
            host = format!("{part}.{host}");
            if self.validate_dns_records(&host) {
                return true;
            }
        }
        false
    }

    /// validateDnsRecords($host)
    fn validate_dns_records(&mut self, host: &str) -> bool {
        let dns_records_result = self.dns_get_record.get_records(host, DNS_A + DNS_MX);
        if dns_records_result.with_error() {
            self.error = Some(InvalidEmail::new(unable_to_get_dns_record::new(), ""));
            return false;
        }
        let mut dns_records = dns_records_result.get_records().to_vec();
        let aaaa_records_result = self.dns_get_record.get_records(host, DNS_AAAA);
        if !aaaa_records_result.with_error() {
            dns_records.extend(aaaa_records_result.get_records().iter().cloned());
        }
        if dns_records.is_empty() {
            self.error = Some(InvalidEmail::new(no_dns_record::new(), ""));
            return false;
        }
        for dns_record in dns_records {
            if !self.validate_mx_record(dns_record) {
                if self.mx_records.is_empty() {
                    self.warnings.set(no_dnsmx_record::CODE, no_dnsmx_record::new());
                }
                return false;
            }
        }
        true
    }

    /// validateMxRecord($dnsRecord)
    fn validate_mx_record(&mut self, dns_record: DnsRecord) -> bool {
        let Some(type_) = &dns_record.type_ else {
            self.error = Some(InvalidEmail::new(no_dns_record::new(), ""));
            return false;
        };
        if type_ != "MX" {
            return true;
        }
        // empty($dnsRecord['target']): '' and '0'
        if matches!(dns_record.target.as_deref(), None | Some("" | "0" | ".")) {
            self.error = Some(InvalidEmail::new(domain_accepts_no_mail::new(), ""));
            return false;
        }
        self.mx_records.push(dns_record);
        true
    }
}

impl EmailValidation for DNSCheckValidation {
    fn is_valid(&mut self, email: &str, _email_lexer: &mut EmailLexer) -> bool {
        // use the input to check DNS if we cannot extract something similar to a domain
        let host = match email.rfind('@') {
            Some(p) => &email[p + 1..],
            None => email,
        };
        // Get the domain parts
        let host_parts: Vec<&str> = host.split('.').collect();
        let is_local_domain = host_parts.len() <= 1;
        let is_reserved_top_level = RESERVED_DNS_TOP_LEVEL_NAMES.contains(host_parts.last().unwrap_or(&""));
        // Exclude reserved top level DNS names
        if is_local_domain || is_reserved_top_level {
            self.error = Some(InvalidEmail::new(local_or_reserved_domain::new(), host));
            return false;
        }
        self.check_dns(host)
    }

    fn get_error(&self) -> Option<InvalidEmail> {
        self.error.clone()
    }

    fn get_warnings(&self) -> Vec<Warning> {
        self.warnings.values()
    }
}
