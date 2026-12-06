//! `HTMLPurifier_AttrDef_CSS_FontFamily`: validates a font family list according to CSS spec

use crate::attr_def::{expand_css_escape, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Value};

/// `HTMLPurifier_AttrDef_CSS_FontFamily`
#[derive(Clone, Default)]
pub struct FontFamily {
    base: AttrDefBase,
}

impl FontFamily {
    /// `new HTMLPurifier_AttrDef_CSS_FontFamily()`
    pub fn new() -> Self {
        FontFamily::default()
    }
}

/// the mask `_- `, letters, digits and every byte from 0x80 up
fn in_mask(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b' ' || c >= 0x80
}

impl AttrDef for FontFamily {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, _context: &Context) -> Option<String> {
        const GENERIC_NAMES: &[&str] = &["serif", "sans-serif", "monospace", "fantasy", "cursive"];
        let allowed_fonts = match config.get("CSS.AllowedFonts") {
            Value::Null => None,
            v => Some(v.lookup()),
        };
        // assume that no font names contain commas in them
        let mut final_ = String::new();
        for font in string.split(',') {
            let mut font = php::trim(font).to_string();
            if font.is_empty() {
                continue;
            }
            // match a generic name
            if GENERIC_NAMES.contains(&font.as_str()) {
                if allowed_fonts.as_ref().map(|a| a.isset(&font)).unwrap_or(true) {
                    final_.push_str(&font);
                    final_.push_str(", ");
                }
                continue;
            }
            // match a quoted name
            let first = font.as_bytes()[0];
            if first == b'"' || first == b'\'' {
                let length = font.len();
                if length <= 2 {
                    continue;
                }
                if font.as_bytes()[length - 1] != first {
                    continue;
                }
                font = php::substr_bytes(&font, 1, length - 1).to_string();
            }
            let font = expand_css_escape(&font);
            // $font is a pure representation of the font name
            if let Some(a) = &allowed_fonts {
                if !a.isset(&font) {
                    continue;
                }
            }
            if php::ctype_alnum(&font) && !font.is_empty() {
                // very simple font, allow it in unharmed
                final_.push_str(&font);
                final_.push_str(", ");
                continue;
            }
            // bugger out on whitespace. form feed (0C) really shouldn't show up regardless
            let font = font.replace(['\n', '\t', '\r', '\x0C'], " ");
            // Here, there are various classes of characters which need to be treated differently:
            //  - Alphanumeric characters are essentially safe.
            //  - Spaces require quoting, though most parsers will do the right thing if there aren't any
            //    characters which need escaping.
            //  - Unicode characters are safe, though in some cases, they need to be escaped.
            //  - Everything else needs escaping, or is outright dangerous; we disallow it.
            if !font.bytes().all(in_mask) {
                continue;
            }
            // these characters are fine, as long as we quote them
            final_.push_str(&format!("'{font}', "));
        }
        let final_ = php::rtrim_chars(&final_, ", ");
        if final_.is_empty() {
            return None;
        }
        Some(final_.to_string())
    }
}
