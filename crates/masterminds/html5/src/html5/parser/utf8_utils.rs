//! `Masterminds\HTML5\Parser\UTF8Utils`

/// The Unicode replacement character
pub const FFFD: &str = "\u{FFFD}";

/// UTF8Utils::countChars(): mb_strlen($string, 'utf-8') (every invalid byte counts as one)
pub fn count_chars(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes).chars().count()
}

/// UTF8Utils::convertToUTF8(): converts to UTF-8 (invalid sequences become U+FFFD) and strips a BOM
pub fn convert_to_utf8(data: &[u8], encoding: &str) -> Vec<u8> {
    let enc = encoding.to_ascii_uppercase().replace('_', "-");
    let mut out: Vec<u8> = match enc.as_str() {
        "ISO-8859-1" | "LATIN1" | "ISO8859-1" => data.iter().map(|&b| b as char).collect::<String>().into_bytes(),
        _ => String::from_utf8_lossy(data).into_owned().into_bytes(),
    };
    if out.starts_with(b"\xEF\xBB\xBF") {
        out.drain(..3);
    }
    out
}

/// UTF8Utils::checkForIllegalCodepoints(): one 'null-character' per NUL, one 'invalid-codepoint'
/// per control character, surrogate or non-character
pub fn check_for_illegal_codepoints(data: &[u8]) -> Vec<String> {
    let mut errors = vec![];
    for _ in data.iter().filter(|&&b| b == 0) {
        errors.push("null-character".to_string());
    }
    for c in String::from_utf8_lossy(data).chars() {
        let cp = c as u32;
        let illegal = matches!(cp, 0x01..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F | 0x80..=0x9F | 0xFDD0..=0xFDEF)
            || (cp & 0xFFFE == 0xFFFE && cp > 0xFFFF)
            || cp == 0xFFFE
            || cp == 0xFFFF;
        if illegal {
            errors.push("invalid-codepoint".to_string());
        }
    }
    errors
}
