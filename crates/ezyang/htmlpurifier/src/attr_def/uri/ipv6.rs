//! `HTMLPurifier_AttrDef_URI_IPv6`: validates an IPv6 address.
//!
//! This function requires brackets to have been removed from address in URI.

use std::sync::OnceLock;

use regex::Regex;

use crate::attr_def::uri::ipv4::IP4;
use crate::attr_def::{AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_URI_IPv6` (extends IPv4)
#[derive(Clone, Default)]
pub struct IPv6 {
    base: AttrDefBase,
}

fn regexes() -> &'static (Regex, Regex, Regex) {
    static R: OnceLock<(Regex, Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            // prefix length `#$pre$#s`
            Regex::new(r"(?:/(?:12[0-8]|1[0-1][0-9]|[1-9][0-9]|[0-9]))(\n?)\z").unwrap(),
            // IPv4-compatiblity check `#(?<=:)ip4$#s` (the lookbehind is checked by hand)
            Regex::new(&format!(r"{IP4}(\n?)\z")).unwrap(),
            Regex::new(r"^[0-9a-fA-F]{4}\n?\z").unwrap(),
        )
    })
}

impl IPv6 {
    /// `new HTMLPurifier_AttrDef_URI_IPv6()`
    pub fn new() -> Self {
        IPv6::default()
    }
    /// `validate()` without configuration
    pub fn validate_ip(&self, a_ip: &str) -> Option<String> {
        let (pre, ip4, piece) = regexes();
        let original = a_ip;
        let mut a_ip = a_ip.to_string();
        // prefix check
        if a_ip.contains('/') {
            match pre.captures(&a_ip) {
                Some(c) => {
                    // the match excludes a final newline that `$` skipped
                    let m = c.get(0).unwrap();
                    let len = m.len() - c.get(1).unwrap().len();
                    let keep = a_ip.len() - len;
                    a_ip.truncate(keep);
                }
                None => return None,
            }
        }
        // IPv4-compatiblity check
        let mut found: Option<(usize, String)> = None;
        for c in ip4.captures_iter(&a_ip) {
            let m = c.get(0).unwrap();
            if m.start() > 0 && a_ip.as_bytes()[m.start() - 1] == b':' {
                let nl = c.get(1).unwrap().len();
                found = Some((m.start(), a_ip[m.start()..m.end() - nl].to_string()));
                break;
            }
        }
        if found.is_none() {
            // a later start may satisfy the lookbehind when the leftmost one does not
            let b = a_ip.as_bytes();
            for i in 1..b.len() {
                if b[i - 1] != b':' {
                    continue;
                }
                if let Some(c) = ip4.captures(&a_ip[i..]) {
                    let m = c.get(0).unwrap();
                    if m.start() == 0 {
                        let nl = c.get(1).unwrap().len();
                        found = Some((i, a_ip[i..i + m.end() - nl].to_string()));
                        break;
                    }
                }
            }
        }
        if let Some((_start, f)) = found {
            let keep = a_ip.len() - f.len();
            a_ip.truncate(keep);
            let ip: Vec<String> = f.split('.').map(|o| format!("{:x}", o.parse::<u32>().unwrap_or(0))).collect();
            a_ip.push_str(&format!("{}{}:{}{}", ip[0], ip[1], ip[2], ip[3]));
        }
        // compression check
        let parts: Vec<&str> = a_ip.split("::").collect();
        let c = parts.len();
        let a: Vec<String>;
        if c > 2 {
            return None;
        } else if c == 2 {
            let mut first: Vec<String> = parts[0].split(':').map(String::from).collect();
            let second: Vec<String> = parts[1].split(':').map(String::from).collect();
            if first.len() + second.len() > 8 {
                return None;
            }
            while first.len() < 8 {
                first.push("0".into());
            }
            let at = 8 - second.len();
            first.splice(at..(at + 8).min(first.len()), second);
            a = first;
        } else {
            a = parts[0].split(':').map(String::from).collect();
        }
        if a.len() != 8 {
            return None;
        }
        // All the pieces should be 16-bit hex strings. Are they?
        for p in &a {
            let padded = format!("{p:0>4}");
            if !piece.is_match(&padded) {
                return None;
            }
        }
        Some(original.to_string())
    }
}

impl AttrDef for IPv6 {
    crate::attr_def_common!();
    fn validate(&self, a_ip: &str, _config: &Config, _context: &Context) -> Option<String> {
        self.validate_ip(a_ip)
    }
}
