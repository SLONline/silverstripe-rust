//! `HTMLPurifier_PercentEncoder`: class that handles operations involving percent-encoding in URIs.
//!
//! Be careful when reusing instances of PercentEncoder. The object you use for normalize() SHOULD NOT be
//! used for encode(), or vice versa.

use crate::php;

/// `HTMLPurifier_PercentEncoder`
#[derive(Clone, Debug)]
pub struct PercentEncoder {
    /// Reserved characters to preserve when using encode().
    preserve: [bool; 256],
}

impl Default for PercentEncoder {
    fn default() -> Self {
        PercentEncoder::new(None)
    }
}

impl PercentEncoder {
    /// String of characters that should be preserved while using encode().
    pub fn new(preserve: Option<&str>) -> Self {
        let mut p = [false; 256];
        // unreserved letters, ought to const-ify
        for i in 48..=57 {
            p[i] = true; // digits
        }
        for i in 65..=90 {
            p[i] = true; // upper-case
        }
        for i in 97..=122 {
            p[i] = true; // lower-case
        }
        p[45] = true; // Dash         -
        p[46] = true; // Period       .
        p[95] = true; // Underscore   _
        p[126] = true; // Tilde        ~
        // extra letters not to escape
        if let Some(extra) = preserve {
            for c in extra.bytes() {
                p[c as usize] = true;
            }
        }
        PercentEncoder { preserve: p }
    }

    /// Our replacement for urlencode, it encodes all non-reserved characters, as well as any extra
    /// characters that were instructed to be preserved.
    ///
    /// Assumes that the string has already been normalized, making any and all percent escape sequences
    /// valid. Percents will not be re-escaped, regardless of their status in $preserve
    pub fn encode(&self, string: &str) -> String {
        let mut ret = String::with_capacity(string.len());
        for c in string.bytes() {
            if c != b'%' && !self.preserve[c as usize] {
                ret.push_str(&format!("%{c:02X}"));
            } else {
                ret.push(c as char);
            }
        }
        ret
    }

    /// Fix up percent-encoding by decoding unreserved characters and normalizing.
    ///
    /// This function does not know how to deal with the specialized characters in the URI, and thus
    /// treats them as preserved. Also, the input string may contain non-ASCII bytes, which are kept.
    pub fn normalize(&self, string: &str) -> String {
        if string.is_empty() {
            return String::new();
        }
        let mut parts = string.split('%');
        let mut ret = parts.next().unwrap_or("").to_string();
        for part in parts {
            let length = part.len();
            if length < 2 {
                ret.push_str("%25");
                ret.push_str(part);
                continue;
            }
            let encoding = php::substr_bytes(part, 0, 2);
            let text = php::substr_bytes(part, 2, length);
            if !php::ctype_xdigit(encoding) {
                ret.push_str("%25");
                ret.push_str(part);
                continue;
            }
            let int = php::hexdec(encoding) as usize;
            if self.preserve[int] {
                ret.push(int as u8 as char);
                ret.push_str(text);
                continue;
            }
            ret.push('%');
            ret.push_str(&php::strtoupper(encoding));
            ret.push_str(text);
        }
        ret
    }
}
