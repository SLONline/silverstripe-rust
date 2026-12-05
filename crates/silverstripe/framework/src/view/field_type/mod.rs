//! Template side of the DBField classes that are not plain strings, ints or dates
//! (SilverStripe\ORM\FieldType). Each PHP class is a struct in its own file; the values are
//! template objects (`Value::Obj`) so they keep their class methods (`$Price.Nice`, …).
//! Until the ORM has its own field_type module the read/write side lives there and these are
//! only for templates.
//!
//! Also the PHP number helpers they need: round() (PHP ≥ 8.4), number_format() and the
//! float → string conversions of `(string)$float` and json_encode().

pub mod db_boolean;
pub mod db_class_name;
pub mod db_currency;
pub mod db_decimal;
pub mod db_double;
pub mod db_enum;
pub mod db_float;
pub mod db_locale;
pub mod db_money;
pub mod db_multi_enum;
pub mod db_percentage;
pub mod db_time;
pub mod dbhtml_varchar;

pub use db_boolean::DBBoolean;
pub use db_class_name::DBClassName;
pub use db_currency::DBCurrency;
pub use db_decimal::DBDecimal;
pub use db_double::DBDouble;
pub use db_enum::DBEnum;
pub use db_float::DBFloat;
pub use db_locale::DBLocale;
pub use db_money::DBMoney;
pub use db_multi_enum::DBMultiEnum;
pub use db_percentage::DBPercentage;
pub use db_time::DBTime;
pub use dbhtml_varchar::DBHTMLVarchar;

use super::dbfield::{field_method, raw2xml};
use super::value::Value;

/// php_intpow10()
fn intpow10(power: i32) -> f64 {
    if !(0..=22).contains(&power) {
        return 10f64.powi(power);
    }
    const P: [f64; 23] = [
        1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18,
        1e19, 1e20, 1e21, 1e22,
    ];
    P[power as usize]
}

/// PHP round($value, $places) – _php_math_round() with PHP_ROUND_HALF_UP (PHP ≥ 8.4)
pub fn php_round(value: f64, places: i32) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let exponent = intpow10(places.abs());
    let scaled = if places > 0 { value * exponent } else { value / exponent };
    let (mut tmp, tmp2) = if value >= 0.0 {
        let t = scaled.floor();
        (t, t + 1.0)
    } else {
        let t = scaled.ceil();
        (t, t - 1.0)
    };
    if (if places > 0 { tmp2 / exponent } else { tmp2 * exponent }) == value {
        tmp = tmp2;
    }
    // This value is beyond our precision, so rounding it is pointless
    if tmp.abs() >= 1e16 {
        return value;
    }
    // php_round_helper() / php_round_get_edge_case()
    let edge = if places > 0 {
        ((tmp + 0.5f64.copysign(tmp)) / exponent).abs()
    } else {
        ((tmp + 0.5f64.copysign(tmp)) * exponent).abs()
    };
    if value.abs() >= edge {
        tmp += 1.0f64.copysign(tmp);
    }
    if places.abs() < 23 {
        if places > 0 { tmp / exponent } else { tmp * exponent }
    } else {
        value
    }
}

/// PHP number_format($num, $decimals) with "." and ","
pub fn number_format(num: f64, decimals: i32) -> String {
    let dec = decimals.max(0) as usize;
    let mut d = php_round(num, dec as i32);
    let mut negative = false;
    if d < 0.0 {
        negative = true;
        d = -d;
    }
    if !d.is_finite() {
        return if d.is_nan() { "nan".into() } else if negative { "-inf".into() } else { "inf".into() };
    }
    let tmp = format!("{d:.dec$}");
    let (int, frac) = match tmp.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (tmp.as_str(), None),
    };
    // a number that rounds to zero is not negative
    if negative && d == 0.0 {
        negative = false;
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

/// zend_gcvt(): `digits` are the significant digits, `decpt` the decimal point position
fn gcvt(negative: bool, digits: &str, decpt: i32, ndigit: i32, exp_char: char) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if if decpt < 0 { decpt < -3 } else { decpt > ndigit } {
        // exponential format (e.g. 1.0e+00)
        let exp = decpt - 1;
        out.push_str(&digits[..1]);
        out.push('.');
        if digits.len() > 1 {
            out.push_str(&digits[1..]);
        } else {
            out.push('0');
        }
        out.push(exp_char);
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&exp.abs().to_string());
    } else if decpt < 0 {
        // standard format 0.
        out.push_str("0.");
        for _ in decpt..0 {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        // standard format
        let decpt = decpt as usize;
        if digits.len() <= decpt {
            out.push_str(digits);
            for _ in digits.len()..decpt {
                out.push('0');
            }
        } else {
            out.push_str(if decpt == 0 { "0" } else { &digits[..decpt] });
            out.push('.');
            out.push_str(&digits[decpt..]);
        }
    }
    out
}

/// Split Rust's `{:e}` output into significant digits (without trailing zeros) and decpt.
fn sci_parts(s: &str) -> (bool, String, i32) {
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let (mant, exp) = s.split_once('e').unwrap_or((s, "0"));
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    (neg, digits, exp.parse::<i32>().unwrap_or(0) + 1)
}

/// `(string)$float` – precision=14
pub fn php_float_to_string(v: f64) -> String {
    if v.is_nan() {
        return "NAN".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-INF".into() } else { "INF".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let (neg, digits, decpt) = sci_parts(&format!("{v:.13e}"));
    gcvt(neg, &digits, decpt, 14, 'E')
}

/// json_encode($float) – serialize_precision=-1 (shortest round-trip digits)
pub fn php_float_to_json(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let (neg, digits, decpt) = sci_parts(&format!("{v:e}"));
    gcvt(neg, &digits, decpt, 17, 'e')
}

/// PHP is_numeric() for strings (leading whitespace allowed, trailing whitespace allowed)
pub fn is_numeric(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    if t.is_empty() {
        return false;
    }
    let b = t.as_bytes();
    let mut i = 0;
    if b[0] == b'+' || b[0] == b'-' {
        i = 1;
    }
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let st = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == st {
            return false;
        }
        i = j;
    }
    i == b.len()
}

/// `(float)$string` for a numeric string
pub fn to_float(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

/// DBField methods (XML, JS, JSON, …) of a numeric field whose RAW() is the float `v`.
pub(crate) fn float_field_method(v: f64, name: &str) -> Option<Value> {
    match name {
        "json" => Some(Value::text(php_float_to_json(v))),
        // DBField::exists() – (bool)$this->value
        "exists" => Some(Value::Bool(v != 0.0)),
        _ => field_method(&php_float_to_string(v), name),
    }
}

/// DBField::forTemplate() – XML()
pub(crate) fn float_for_template(v: f64) -> String {
    raw2xml(&php_float_to_string(v))
}
