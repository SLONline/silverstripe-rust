//! PHP intl's `idn_to_ascii($domain, IDNA_DEFAULT, INTL_IDNA_VARIANT_UTS46, $info)` as egulias calls it:
//! ICU 57's UTS #46 nameToASCII with the default options – transitional processing (ß → ss, ς → σ, ZWJ and
//! ZWNJ dropped), no STD3 rules, no Bidi or CONTEXTJ checks. The errors are `$info['errors']`; the result is
//! PHP's false (None) on any error or at 255 bytes or more. The mapping and NFC are the icu_normalizer
//! UTS #46 data.

use icu_normalizer::uts46::Uts46MapperBorrowed;
use icu_properties::props::GeneralCategory;
use icu_properties::CodePointMapData;

/// PHP intl `IDNA_ERROR_EMPTY_LABEL`.
pub const IDNA_ERROR_EMPTY_LABEL: u32 = 1;
/// PHP intl `IDNA_ERROR_LABEL_TOO_LONG`.
pub const IDNA_ERROR_LABEL_TOO_LONG: u32 = 2;
/// PHP intl `IDNA_ERROR_DOMAIN_NAME_TOO_LONG`.
pub const IDNA_ERROR_DOMAIN_NAME_TOO_LONG: u32 = 4;
/// PHP intl `IDNA_ERROR_LEADING_HYPHEN`.
pub const IDNA_ERROR_LEADING_HYPHEN: u32 = 8;
/// PHP intl `IDNA_ERROR_TRAILING_HYPHEN`.
pub const IDNA_ERROR_TRAILING_HYPHEN: u32 = 0x10;
/// PHP intl `IDNA_ERROR_HYPHEN_3_4`.
pub const IDNA_ERROR_HYPHEN_3_4: u32 = 0x20;
/// PHP intl `IDNA_ERROR_LEADING_COMBINING_MARK`.
pub const IDNA_ERROR_LEADING_COMBINING_MARK: u32 = 0x40;
/// PHP intl `IDNA_ERROR_DISALLOWED`.
pub const IDNA_ERROR_DISALLOWED: u32 = 0x80;
/// PHP intl `IDNA_ERROR_PUNYCODE`.
pub const IDNA_ERROR_PUNYCODE: u32 = 0x100;
/// PHP intl `IDNA_ERROR_INVALID_ACE_LABEL`.
pub const IDNA_ERROR_INVALID_ACE_LABEL: u32 = 0x400;

/// idn_to_ascii(): the ASCII domain, None for PHP's false
pub fn idn_to_ascii(domain: &str) -> Option<String> {
    let (ascii, errors) = name_to_ascii(domain);
    (errors == 0 && ascii.len() < 255).then_some(ascii)
}

/// uidna_nameToASCII(): the processed domain and the errors
pub fn name_to_ascii(domain: &str) -> (String, u32) {
    let mapper = Uts46MapperBorrowed::new();
    let mut errors = 0;
    // ICU maps from the start of the label with the first non-ASCII character on; a label that maps to
    // nothing there is an empty label even at the end
    let first_non_ascii_label = domain.find(|c: char| !c.is_ascii()).map(|p| domain[..p].matches('.').count());
    let last_label = domain.matches('.').count();
    // transitional processing of the deviation characters
    let pre: String = domain
        .chars()
        .flat_map(|c| match c {
            'ß' | '\u{1E9E}' => vec!['s', 's'],
            'ς' => vec!['σ'],
            '\u{200C}' | '\u{200D}' => vec![],
            c => vec![c],
        })
        .collect();
    let mapped: String = mapper.map_normalize(pre.chars()).collect();
    let labels: Vec<&str> = mapped.split('.').collect();
    let last = labels.len() - 1;
    let mut out: Vec<String> = Vec::with_capacity(labels.len());
    for (i, label) in labels.iter().enumerate() {
        if label.is_empty() {
            // the empty label after a trailing dot is the root
            let root = i == last && i > 0 && first_non_ascii_label.is_none_or(|f| f < last_label || domain.ends_with('.'));
            if !root {
                errors |= IDNA_ERROR_EMPTY_LABEL;
            }
            out.push(String::new());
            continue;
        }
        let ascii = match label.strip_prefix("xn--") {
            // a bare prefix is an empty label
            Some("") => {
                errors |= IDNA_ERROR_EMPTY_LABEL;
                label.to_string()
            }
            Some(ace) => match idna::punycode::decode_to_string(ace) {
                // the label becomes U+FFFD
                None => {
                    errors |= IDNA_ERROR_PUNYCODE;
                    "xn--zn7c".to_string()
                }
                Some(decoded) => {
                    // an ACE label stands for a mapped, normalized label (ICU 57 lets an ASCII one be)
                    if mapper.normalize_validate(decoded.chars()).collect::<String>() != decoded {
                        errors |= IDNA_ERROR_INVALID_ACE_LABEL;
                    }
                    errors |= label_errors(&decoded);
                    label.to_string()
                }
            },
            None => {
                errors |= label_errors(label);
                if label.is_ascii() {
                    label.to_string()
                } else {
                    format!("xn--{}", idna::punycode::encode_str(label).unwrap_or_default())
                }
            }
        };
        if ascii.len() > 63 {
            errors |= IDNA_ERROR_LABEL_TOO_LONG;
        }
        out.push(ascii);
    }
    let result = out.join(".");
    let max = if result.ends_with('.') { 254 } else { 253 };
    if result.len() > max {
        errors |= IDNA_ERROR_DOMAIN_NAME_TOO_LONG;
    }
    (result, errors)
}

/// the label validity checks ICU makes with the default options
fn label_errors(label: &str) -> u32 {
    let gc = CodePointMapData::<GeneralCategory>::new();
    let mut errors = 0;
    // disallowed characters were mapped to U+FFFD
    if label.contains('\u{FFFD}') {
        errors |= IDNA_ERROR_DISALLOWED;
    }
    if label.starts_with('-') {
        errors |= IDNA_ERROR_LEADING_HYPHEN;
    }
    if label.ends_with('-') {
        errors |= IDNA_ERROR_TRAILING_HYPHEN;
    }
    if label.len() >= 4 && &label.as_bytes()[2..4] == b"--" {
        errors |= IDNA_ERROR_HYPHEN_3_4;
    }
    let first = label.chars().next().map(|c| gc.get(c));
    if matches!(first, Some(GeneralCategory::NonspacingMark | GeneralCategory::SpacingMark | GeneralCategory::EnclosingMark)) {
        errors |= IDNA_ERROR_LEADING_COMBINING_MARK;
    }
    errors
}
