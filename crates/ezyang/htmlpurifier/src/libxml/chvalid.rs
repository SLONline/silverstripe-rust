//! Character classes of libxml2 2.10.3 (chvalid.h / parserInternals.h) used by the HTML parser.

use super::tables::{BASE_CHAR_RANGES, COMBINING_RANGES, DIGIT_RANGES, EXTENDER_RANGES, PUBID_CHAR_TAB};

fn in_range(c: u32, ranges: &[(u32, u32)]) -> bool {
    ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi)
}

/// IS_BLANK_CH
pub(crate) fn is_blank_ch(c: u32) -> bool {
    c == 0x20 || (0x9..=0xa).contains(&c) || c == 0xd
}

/// IS_CHAR (xmlIsCharQ)
pub(crate) fn is_char(c: u32) -> bool {
    if c < 0x100 {
        (0x9..=0xa).contains(&c) || c == 0xd || 0x20 <= c
    } else {
        (0x100..=0xd7ff).contains(&c) || (0xe000..=0xfffd).contains(&c) || (0x10000..=0x10ffff).contains(&c)
    }
}

/// IS_CHAR_CH (xmlIsChar_ch)
pub(crate) fn is_char_ch(c: u8) -> bool {
    (0x9..=0xa).contains(&c) || c == 0xd || 0x20 <= c
}

/// IS_PUBIDCHAR_CH
pub(crate) fn is_pubid_char_ch(c: u8) -> bool {
    PUBID_CHAR_TAB[c as usize] != 0
}

/// IS_BASECHAR (xmlIsBaseCharQ)
fn is_base_char(c: u32) -> bool {
    if c < 0x100 {
        (0x41..=0x5a).contains(&c) || (0x61..=0x7a).contains(&c) || (0xc0..=0xd6).contains(&c)
            || (0xd8..=0xf6).contains(&c) || 0xf8 <= c
    } else {
        in_range(c, BASE_CHAR_RANGES)
    }
}

/// IS_IDEOGRAPHIC (xmlIsIdeographicQ)
fn is_ideographic(c: u32) -> bool {
    c >= 0x100 && ((0x4e00..=0x9fa5).contains(&c) || c == 0x3007 || (0x3021..=0x3029).contains(&c))
}

/// IS_LETTER
pub(crate) fn is_letter(c: u32) -> bool {
    is_base_char(c) || is_ideographic(c)
}

/// IS_DIGIT (xmlIsDigitQ)
pub(crate) fn is_digit(c: u32) -> bool {
    if c < 0x100 {
        (0x30..=0x39).contains(&c)
    } else {
        in_range(c, DIGIT_RANGES)
    }
}

/// IS_COMBINING (xmlIsCombiningQ)
pub(crate) fn is_combining(c: u32) -> bool {
    c >= 0x100 && in_range(c, COMBINING_RANGES)
}

/// IS_EXTENDER (xmlIsExtenderQ)
pub(crate) fn is_extender(c: u32) -> bool {
    if c < 0x100 {
        c == 0xb7
    } else {
        in_range(c, EXTENDER_RANGES)
    }
}

/// IS_ASCII_LETTER
pub(crate) fn is_ascii_letter(c: u8) -> bool {
    c.is_ascii_alphabetic()
}

/// IS_ASCII_DIGIT
pub(crate) fn is_ascii_digit(c: u8) -> bool {
    c.is_ascii_digit()
}
