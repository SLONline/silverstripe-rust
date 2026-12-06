//! Variant names (`ImageManipulation::variantName()`) and helpers shared by the image code.

use std::path::Path;

/// One argument of a manipulation as PHP json_encode()s it
#[derive(Clone, Debug, PartialEq)]
pub enum VArg {
    /// An integer argument.
    Int(i64),
    /// A string argument.
    Str(String),
}

impl From<i64> for VArg {
    fn from(i: i64) -> Self {
        VArg::Int(i)
    }
}

/// json_encode() of a string (default flags: `/` and non-ASCII escaped)
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `$format . Convert::base64url_encode($args)` (base64 of json_encode, `+/` → `~_`, no padding)
pub fn variant_name_args(format: &str, args: &[VArg]) -> String {
    let json = format!(
        "[{}]",
        args.iter()
            .map(|a| match a {
                VArg::Int(i) => i.to_string(),
                VArg::Str(s) => json_string(s),
            })
            .collect::<Vec<_>>()
            .join(",")
    );
    let b = base64_encode(json.as_bytes()).replace('+', "~").replace('/', "_");
    format!("{format}{}", b.trim_end_matches('='))
}

/// variantName() with integer arguments
pub fn variant_name(format: &str, args: &[i64]) -> String {
    variant_name_args(format, &args.iter().map(|a| VArg::Int(*a)).collect::<Vec<_>>())
}

/// Filename of a variant in the natural layout: `dir/name__Variant.ext`
pub fn variant_filename(filename: &str, variant: &str) -> String {
    crate::file_id::build_file_id(crate::file_id::Helper::Natural, filename, "", variant, true).unwrap_or_default()
}

/// Width/height as the image backend reports them
pub fn dimensions(path: &Path) -> Option<(i64, i64)> {
    crate::gd::dimensions(path)
}

const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// base64_encode()
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for c in input.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// base64_decode() (lenient about missing padding)
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in input.bytes() {
        if c == b'=' {
            break;
        }
        let v = T.iter().position(|t| *t == c)? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant() {
        assert_eq!(variant_name("ResizedImage", &[200, 150]), "ResizedImageWzIwMCwxNTBd");
        assert_eq!(variant_name("ResizedImage", &[100, 75]), "ResizedImageWzEwMCw3NV0");
        assert_eq!(variant_name("Fill", &[100, 80]), "FillWzEwMCw4MF0");
        assert_eq!(
            variant_name_args("Pad", &[VArg::Int(120), VArg::Int(120), VArg::Str("FFFFFF".into()), VArg::Int(0)]),
            "PadWzEyMCwxMjAsIkZGRkZGRiIsMF0"
        );
        assert_eq!(variant_filename("Uploads/photo.jpg", "ResizedImageWzIwMCwxNTBd"), "Uploads/photo__ResizedImageWzIwMCwxNTBd.jpg");
        assert_eq!(base64_decode("WzEwMF0").unwrap(), b"[100]");
    }
}

/// SilverStripe\Assets\Image – the ORM class (no table of its own)
pub static SPEC: framework::orm::data_object_schema::ClassSpec = framework::orm::data_object_schema::ClassSpec {
    class: crate::IMAGE_CLASS,
    parent: crate::file::CLASS,
    table_name: Some("Image"),
    db: &[],
    has_one: &[],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: framework::orm::data_object::NoHooks = framework::orm::data_object::NoHooks;
