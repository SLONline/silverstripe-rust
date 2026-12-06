//! `Masterminds\HTML5\Parser\CharacterReference`

use crate::html5::entities::ENTITIES;

/// CharacterReference::lookupName(): the character(s) of a named entity (without `&` and `;`)
pub fn lookup_name(name: &str) -> Option<&'static str> {
    ENTITIES.binary_search_by(|(k, _)| k.cmp(&name)).ok().map(|i| ENTITIES[i].1)
}

/// CharacterReference::lookupDecimal(): mb_decode_numericentity('&#N;', [0, 0x2FFFF, 0, 0xFFFF], 'utf-8')
pub fn lookup_decimal(digits: &str) -> String {
    let literal = || format!("&#{digits};");
    if digits.is_empty() {
        return literal();
    }
    match digits.parse::<u64>() {
        Ok(n) if n <= 0x2FFFF => match char::from_u32(n as u32) {
            Some(c) => c.to_string(),
            None => "?".to_string(),
        },
        _ => literal(),
    }
}

/// CharacterReference::lookupHex(): lookupDecimal(hexdec($hex))
pub fn lookup_hex(hex: &str) -> String {
    // hexdec() ignores non-hex characters and turns into a float past PHP_INT_MAX
    let digits: String = hex.chars().filter(char::is_ascii_hexdigit).collect();
    let n = u128::from_str_radix(&digits, 16).unwrap_or(u128::MAX);
    lookup_decimal(&n.to_string())
}
