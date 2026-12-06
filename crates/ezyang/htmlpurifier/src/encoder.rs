//! `HTMLPurifier_Encoder`: a UTF-8 specific character encoder that handles cleaning and transforming.
//!
//! Conversions to and from other encodings use iconv in PHP; this port converts with `encoding_rs`
//! where the encoding is known (with iconv's `//IGNORE` behaviour of dropping what cannot be converted).

use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_Encoder` (static methods only)
pub struct Encoder;

/// `ICONV_OK`
pub const ICONV_OK: i64 = 0;
/// `ICONV_TRUNCATES`
pub const ICONV_TRUNCATES: i64 = 1;
/// `ICONV_UNUSABLE`
pub const ICONV_UNUSABLE: i64 = 2;

impl Encoder {
    /// Cleans a UTF-8 string for well-formedness and SGML validity
    ///
    /// It will parse according to UTF-8 and return a valid UTF8 string, with non-SGML codepoints excluded.
    pub fn clean_utf8(s: &str) -> String {
        Self::clean_utf8_bytes(s.as_bytes())
    }

    /// `cleanUTF8()` over raw bytes
    pub fn clean_utf8_bytes(b: &[u8]) -> String {
        // the fast path: '/^[\x{9}\x{A}\x{D}\x{20}-\x{7E}\x{A0}-\x{D7FF}\x{E000}-\x{FFFD}\x{10000}-\x{10FFFF}]*$/Du'
        if let Ok(s) = std::str::from_utf8(b) {
            if s.chars().all(|c| {
                let c = c as u32;
                c == 0x9 || c == 0xA || c == 0xD || (0x20..=0x7E).contains(&c) || (0xA0..=0xD7FF).contains(&c) || (0xE000..=0xFFFD).contains(&c) || (0x10000..=0x10FFFF).contains(&c)
            }) {
                return s.to_string();
            }
        }
        let mut m_state = 0u32;
        let mut m_ucs4: u64 = 0;
        let mut m_bytes = 1u32;
        let mut out: Vec<u8> = Vec::with_capacity(b.len());
        let mut chr: Vec<u8> = Vec::new();
        for &inb in b {
            let in_ = inb as u64;
            chr.push(inb);
            if m_state == 0 {
                if 0 == (0x80 & in_) {
                    if (in_ <= 31 || in_ == 127) && !(in_ == 9 || in_ == 13 || in_ == 10) {
                        // control characters are dropped
                    } else {
                        out.extend_from_slice(&chr);
                    }
                    chr.clear();
                    m_bytes = 1;
                } else if 0xC0 == (0xE0 & in_) {
                    m_ucs4 = (in_ & 0x1F) << 6;
                    m_state = 1;
                    m_bytes = 2;
                } else if 0xE0 == (0xF0 & in_) {
                    m_ucs4 = (in_ & 0x0F) << 12;
                    m_state = 2;
                    m_bytes = 3;
                } else if 0xF0 == (0xF8 & in_) {
                    m_ucs4 = (in_ & 0x07) << 18;
                    m_state = 3;
                    m_bytes = 4;
                } else if 0xF8 == (0xFC & in_) {
                    m_ucs4 = (in_ & 0x03) << 24;
                    m_state = 4;
                    m_bytes = 5;
                } else if 0xFC == (0xFE & in_) {
                    m_ucs4 = (in_ & 1) << 30;
                    m_state = 5;
                    m_bytes = 6;
                } else {
                    m_state = 0;
                    m_ucs4 = 0;
                    m_bytes = 1;
                    chr.clear();
                }
            } else if 0x80 == (0xC0 & in_) {
                let shift = (m_state - 1) * 6;
                m_ucs4 |= (in_ & 0x3F) << shift;
                m_state -= 1;
                if m_state == 0 {
                    if (m_bytes == 2 && m_ucs4 < 0x80)
                        || (m_bytes == 3 && m_ucs4 < 0x800)
                        || (m_bytes == 4 && m_ucs4 < 0x10000)
                        || m_bytes > 4
                        || (m_ucs4 & 0xFFFF_F800) == 0xD800
                        || m_ucs4 > 0x10FFFF
                    {
                        // malformed: dropped
                    } else if m_ucs4 != 0xFEFF
                        && (m_ucs4 == 0x9
                            || m_ucs4 == 0xA
                            || m_ucs4 == 0xD
                            || (0x20..=0x7E).contains(&m_ucs4)
                            || (0xA0..=0xD7FF).contains(&m_ucs4)
                            || (0xE000..=0xFFFD).contains(&m_ucs4)
                            || (0x10000..=0x10FFFF).contains(&m_ucs4))
                    {
                        out.extend_from_slice(&chr);
                    }
                    m_state = 0;
                    m_ucs4 = 0;
                    m_bytes = 1;
                    chr.clear();
                }
            } else {
                m_state = 0;
                m_ucs4 = 0;
                m_bytes = 1;
                chr.clear();
            }
        }
        // only complete, valid sequences were copied
        String::from_utf8(out).unwrap_or_default()
    }

    /// Translates a Unicode codepoint into its corresponding UTF-8 character.
    pub fn unichr(code: i64) -> String {
        if !(0..=1114111).contains(&code) || (55296..=57343).contains(&code) {
            return String::new();
        }
        char::from_u32(code as u32).map(|c| c.to_string()).unwrap_or_default()
    }

    /// `unichr()` of a float code point (the result of `hexdec()` on a long string)
    pub fn unichr_f(code: f64) -> String {
        if !(0.0..=1114111.0).contains(&code) {
            return String::new();
        }
        Self::unichr(code as i64)
    }

    /// `iconvAvailable()`: the conversions do not depend on iconv here
    pub fn iconv_available() -> bool {
        true
    }

    /// `testIconvTruncateBug()`: there is no iconv truncation bug to work around
    pub fn test_iconv_truncate_bug() -> i64 {
        ICONV_OK
    }

    /// Convert a string to UTF-8 based on configuration.
    pub fn convert_to_utf8(s: &[u8], config: &Config, _context: &Context) -> String {
        let encoding = config.get_str("Core.Encoding");
        if encoding == "utf-8" {
            return String::from_utf8_lossy(s).into_owned();
        }
        let decoded: String = if let Some(max) = Self::iconv_single_byte_max(&encoding) {
            // iconv's ISO-8859-1 and ASCII are the code points themselves (encoding_rs maps these labels
            // to windows-1252)
            s.iter().filter(|b| u32::from(**b) <= max).map(|b| char::from(*b)).collect()
        } else {
            let Some(enc) = encoding_rs::Encoding::for_label(encoding.as_bytes()) else {
                crate::php::throw("Exception", format!("Invalid encoding {encoding}"));
            };
            let (decoded, _) = enc.decode_without_bom_handling(s);
            // iconv //IGNORE drops what it cannot convert
            decoded.chars().filter(|c| *c != '\u{FFFD}').collect()
        };
        let fix = Self::test_encoding_supports_ascii(&encoding, false);
        let pairs: Vec<(&str, &str)> = fix.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        crate::php::strtr(&decoded, &pairs)
    }

    /// Converts a string from UTF-8 based on configuration.
    pub fn convert_from_utf8(s: &str, config: &Config, _context: &Context) -> Vec<u8> {
        let encoding = config.get_str("Core.Encoding");
        let escape = config.get_bool("Core.EscapeNonASCIICharacters");
        let s = if escape { Self::convert_to_ascii_dumb_lossless(s) } else { s.to_string() };
        if encoding == "utf-8" {
            return s.into_bytes();
        }
        let single_byte = Self::iconv_single_byte_max(&encoding);
        let enc = match single_byte {
            Some(_) => encoding_rs::WINDOWS_1252,
            None => match encoding_rs::Encoding::for_label(encoding.as_bytes()) {
                Some(e) => e,
                None => crate::php::throw("Exception", "Encoding not supported"),
            },
        };
        let ascii_fix = Self::test_encoding_supports_ascii(&encoding, false);
        let mut s = s;
        if !escape && !ascii_fix.is_empty() {
            let clear: Vec<(&str, &str)> = ascii_fix.iter().map(|(u, _)| (u.as_str(), "")).collect();
            s = crate::php::strtr(&s, &clear);
        }
        let flip: Vec<(&str, &str)> = ascii_fix.iter().map(|(u, n)| (n.as_str(), u.as_str())).collect();
        let s = crate::php::strtr(&s, &flip);
        // //IGNORE: characters the encoding lacks are dropped
        let mut out = Vec::new();
        for c in s.chars() {
            if let Some(max) = single_byte {
                if (c as u32) <= max {
                    out.push(c as u32 as u8);
                }
                continue;
            }
            let mut buf = [0u8; 4];
            let (bytes, _, had_errors) = enc.encode(c.encode_utf8(&mut buf));
            if !had_errors {
                out.extend_from_slice(&bytes);
            }
        }
        out
    }

    /// The highest code point of the single-byte encodings iconv implements as the code points themselves
    /// (ISO-8859-1 and ASCII), None for any other encoding
    fn iconv_single_byte_max(encoding: &str) -> Option<u32> {
        match encoding.to_ascii_lowercase().as_str() {
            "iso-8859-1" | "iso8859-1" | "iso_8859-1" | "iso_8859-1:1987" | "latin1" | "l1" | "cp819" | "ibm819" | "iso-ir-100"
            | "csisolatin1" => Some(0xFF),
            "us-ascii" | "ascii" | "ansi_x3.4-1968" | "iso646-us" | "us" | "csascii" => Some(0x7F),
            _ => None,
        }
    }

    /// Converts a string to ASCII, using numeric entities for all non-ASCII characters.
    pub fn convert_to_ascii_dumb_lossless(s: &str) -> String {
        let mut bytesleft: i64 = 0;
        let mut result = String::new();
        let mut working: i64 = 0;
        for &b in s.as_bytes() {
            let bytevalue = b as i64;
            if bytevalue <= 0x7F {
                result.push(b as char);
                bytesleft = 0;
            } else if bytevalue <= 0xBF {
                working <<= 6;
                working += bytevalue & 0x3F;
                bytesleft -= 1;
                if bytesleft <= 0 {
                    result.push_str(&format!("&#{working};"));
                }
            } else if bytevalue <= 0xDF {
                working = bytevalue & 0x1F;
                bytesleft = 1;
            } else if bytevalue <= 0xEF {
                working = bytevalue & 0x0F;
                bytesleft = 2;
            } else {
                working = bytevalue & 0x07;
                bytesleft = 3;
            }
        }
        result
    }

    /// This expensive function tests whether or not a given character encoding supports ASCII.
    /// 7/8-bit encodings like Shift_JIS will fail this test, and require special processing.
    /// Returns the UTF-8 characters to their ASCII equivalents.
    pub fn test_encoding_supports_ascii(encoding: &str, bypass: bool) -> Vec<(String, String)> {
        if !bypass {
            let lenc = crate::php::strtolower(encoding);
            match lenc.as_str() {
                "shift_jis" => return vec![("\u{A5}".into(), "\\".into()), ("\u{203E}".into(), "~".into())],
                "johab" => return vec![("\u{20A9}".into(), "\\".into())],
                _ => {}
            }
            if lenc.starts_with("iso-8859-") {
                return Vec::new();
            }
        }
        let Some(enc) = encoding_rs::Encoding::for_label(encoding.as_bytes()) else {
            return Vec::new();
        };
        let mut ret = Vec::new();
        for i in 0x20u8..=0x7E {
            let c = (i as char).to_string();
            let (r, _, errors) = enc.encode(&c);
            let r_ok = !errors;
            let back = enc.decode_without_bom_handling(&r).0.into_owned();
            if (r_ok && r.is_empty()) || (r_ok && r.as_ref() == c.as_bytes() && back != c) {
                ret.push((enc.decode_without_bom_handling(c.as_bytes()).0.into_owned(), c));
            }
        }
        ret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean() {
        assert_eq!(Encoder::clean_utf8("a\u{1}b\u{feff}c"), "abc");
        assert_eq!(Encoder::clean_utf8("ok\u{feff}"), "ok\u{feff}");
        assert_eq!(Encoder::clean_utf8_bytes(b"a\xffb\xc3\xa9"), "abé");
        assert_eq!(Encoder::unichr(233), "é");
        assert_eq!(Encoder::unichr(0xD800), "");
        assert_eq!(Encoder::convert_to_ascii_dumb_lossless("aé€"), "a&#233;&#8364;");
    }
}
