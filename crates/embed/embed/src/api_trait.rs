//! `Embed\ApiTrait` – typed reads (str, html, int, url) of the data of an API (OEmbed, Metas,
//! LinkedData); the data is what json_decode($json, true) gives

use crate::json::Json;

/// (string) of a PHP scalar
pub fn scalar_string(v: &Json) -> Option<String> {
    match v {
        Json::Str(s) => Some(s.clone()),
        Json::Bool(true) => Some("1".into()),
        Json::Bool(false) => Some(String::new()),
        Json::Int(i) => Some(i.to_string()),
        Json::Float(f) => Some(php_float(*f)),
        _ => None,
    }
}

/// (string) of a float (precision 14 as PHP's serialize_precision -1 prints the shortest form)
fn php_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// array_shift() of an array value: its first element (null when empty); other values stay
pub fn shift(v: Json) -> Json {
    match v {
        Json::List(a) => a.into_iter().next().unwrap_or(Json::Null),
        Json::Map(o) => o.into_iter().next().map(|(_, v)| v).unwrap_or(Json::Null),
        v => v,
    }
}

/// is_numeric()
pub fn is_numeric(v: &Json) -> bool {
    match v {
        Json::Int(_) | Json::Float(_) => true,
        Json::Str(s) => is_numeric_str(s),
        _ => false,
    }
}

/// is_numeric() of a string: optional leading whitespace (and trailing), a decimal number
pub fn is_numeric_str(s: &str) -> bool {
    let ws = [' ', '\t', '\n', '\r', '\x0B', '\x0C'];
    let t = s.trim_start_matches(ws).trim_end_matches(ws);
    let b = t.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - digits_start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - fs;
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let es = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == es {
            return false;
        }
    }
    i == b.len()
}

/// (int) of a numeric value
pub fn to_int(v: &Json) -> i64 {
    match v {
        Json::Int(i) => *i,
        Json::Float(f) => *f as i64,
        Json::Str(s) => {
            let t = s.trim();
            t.parse::<i64>().unwrap_or_else(|_| t.parse::<f64>().map(|f| f as i64).unwrap_or(0))
        }
        Json::Bool(b) => *b as i64,
        _ => 0,
    }
}

/// get(...$keys) of the trait: nested keys, null unless every key is set
pub fn get_path(data: &Json, keys: &[&str]) -> Option<Json> {
    let mut v = data;
    for k in keys {
        v = v.get(k)?;
        if v.is_null() {
            return None;
        }
    }
    Some(v.clone())
}

/// str(): the first value of an array, cleaned
pub fn str_of(value: Option<Json>) -> Option<String> {
    let v = shift(value?);
    crate::functions::clean(&scalar_string(&v)?, false)
}

/// strAll(): the cleaned strings of (array) $value
pub fn str_all_of(value: Option<Json>) -> Vec<String> {
    let all = match value {
        None | Some(Json::Null) => vec![],
        Some(v @ (Json::List(_) | Json::Map(_))) => v.values(),
        Some(v) => vec![v],
    };
    all.iter().filter_map(|v| v.as_str().and_then(|s| crate::functions::clean(s, false))).collect()
}

/// html(): str() keeping the HTML
pub fn html_of(value: Option<Json>) -> Option<String> {
    let v = shift(value?);
    crate::functions::clean(&scalar_string(&v)?, true)
}

/// int()
pub fn int_of(value: Option<Json>) -> Option<i64> {
    let v = shift(value?);
    is_numeric(&v).then(|| to_int(&v))
}

/// rawUrl(): a string without tabs and newlines, null when empty
pub fn raw_url_of(value: Option<Json>) -> Option<String> {
    let v = shift(value?);
    let Json::Str(s) = v else { return None };
    let s = s.replace(['\t', '\r', '\n'], "");
    let s = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B'));
    (!s.is_empty()).then(|| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::decode;

    #[test]
    fn typed_reads() {
        let d = decode(r#"{"title": " A &amp; B ", "width": "640", "w2": 3.0, "list": ["x", "y"], "n": null}"#).unwrap();
        assert_eq!(str_of(get_path(&d, &["title"])).as_deref(), Some("A & B"));
        assert_eq!(int_of(get_path(&d, &["width"])), Some(640));
        assert_eq!(int_of(get_path(&d, &["w2"])), Some(3));
        assert_eq!(str_of(get_path(&d, &["list"])).as_deref(), Some("x"));
        assert_eq!(get_path(&d, &["n"]), None);
        assert_eq!(int_of(Some(Json::Str("640px".into()))), None);
        assert!(is_numeric_str(" 12") && is_numeric_str("1e3") && !is_numeric_str("1e") && !is_numeric_str("."));
    }
}
