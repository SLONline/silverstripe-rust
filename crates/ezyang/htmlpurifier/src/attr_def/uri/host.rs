//! `HTMLPurifier_AttrDef_URI_Host`: validates a host according to the IPv4, IPv6 and DNS (future)
//! specifications.
//!
//! PHP converts internationalized names with intl's `idn_to_ascii()` (UTS #46, non-transitional); the
//! `idna` crate does the same processing.

use regex::Regex;

use crate::attr_def::uri::ipv4::IPv4;
use crate::attr_def::uri::ipv6::IPv6;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_URI_Host`
#[derive(Clone, Default)]
pub struct Host {
    base: AttrDefBase,
    /// IPv4 sub-validator.
    ipv4: IPv4,
    /// IPv6 sub-validator.
    ipv6: IPv6,
}

/// `idn_to_ascii($string, IDNA_NONTRANSITIONAL_TO_ASCII, INTL_IDNA_VARIANT_UTS46)`
fn idn_to_ascii(s: &str) -> Option<String> {
    use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
    Uts46::new()
        .to_ascii(s.as_bytes(), AsciiDenyList::EMPTY, Hyphens::Check, DnsLength::VerifyAllowRootDot)
        .ok()
        .map(|c| c.into_owned())
}

fn host_regexes(underscore: bool) -> (Regex, Regex) {
    use std::sync::OnceLock;
    static R: OnceLock<[(Regex, Regex); 2]> = OnceLock::new();
    let all = R.get_or_init(|| {
        let make = |u: &str| {
            // The productions describing this are:
            let an = format!("[a-z0-9{u}]"); // alphanum
            let and = format!("[a-z0-9\\-{u}]"); // alphanum | "-"
            // domainlabel = alphanum | alphanum *( alphanum | "-" ) alphanum
            let domainlabel = format!("{an}(?:{and}*{an})?");
            // toplabel = alpha | alpha *( alphanum | "-" ) alphanum
            // (the PHP code relaxes this to alphanum and rejects an all-numeric top label separately)
            let toplabel = format!("{an}(?:{and}*{an})?");
            (
                Regex::new(&format!(r"(?i)^(?:{domainlabel}\.)*({toplabel})\.?\n?\z")).unwrap(),
                Regex::new(&format!(r"(?i)^({domainlabel}\.)*{toplabel}\.?\n?\z")).unwrap(),
            )
        };
        [make(""), make("_")]
    });
    all[underscore as usize].clone()
}

impl Host {
    /// `new HTMLPurifier_AttrDef_URI_Host()`
    pub fn new() -> Self {
        Host::default()
    }

    /// `validate()` (the host is a string; '' is valid)
    pub fn validate_host(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        let length = string.len();
        // empty hostname is OK; it's usually semantically equivalent: the default host as defined by a URI
        // scheme is used:
        //
        //      If the URI scheme defines a default for host, then that default applies when the host
        //      subcomponent is undefined or when the registered name is empty (zero length).
        if string.is_empty() {
            return Some(String::new());
        }
        let b = string.as_bytes();
        if length > 1 && b[0] == b'[' && b[length - 1] == b']' {
            //IP-literal = "[" ( IPv6address / IPvFuture ) "]"
            let ip = php::substr_bytes(string, 1, length - 1);
            let valid = self.ipv6.validate_ip(ip)?;
            return Some(format!("[{valid}]"));
        }
        // need to do checks on unusual encodings too
        if let Some(ipv4) = self.ipv4.validate_ip(string) {
            return Some(ipv4);
        }
        // A regular domain name.
        // This doesn't match I18N domain names, but we don't have proper IRI support, so they should be
        // escaped and validated later.
        let underscore = config.get_bool("Core.AllowHostnameUnderscore");
        let (r1, r2) = host_regexes(underscore);
        // Note: toplabel used to be alpha only, but RFC 3696 permits numbers as long as the toplabel isn't
        // all numeric.
        if let Some(m) = r1.captures(string) {
            if !php::ctype_digit(m.get(1).map(|x| x.as_str()).unwrap_or("")) {
                return Some(string.to_string());
            }
        }
        // PHP has intl, so idn_to_ascii() is used (false on failure, which never matches below)
        let string = idn_to_ascii(string).unwrap_or_default();
        // Try again
        if r2.is_match(&string) {
            return Some(string);
        }
        None
    }
}

impl AttrDef for Host {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        self.validate_host(string, config, context)
    }
}
