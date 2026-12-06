//! `parse_ini_file($filename, true)` as `HTMLPurifier_Config::loadIni()` uses it (sections become
//! namespaces). Not a PHP class.

use crate::php::{Key, PArray, Value};

/// reads an INI file with sections; values are strings as PHP returns them in INI_SCANNER_NORMAL mode
pub fn parse_ini_file(filename: &str) -> PArray<Value> {
    let Ok(text) = std::fs::read_to_string(filename) else {
        crate::php::trigger_error(format!("parse_ini_file({filename}): Failed to open stream: No such file or directory"), crate::php::Level::Warning);
        return PArray::new();
    };
    parse_ini_string(&text)
}

/// `parse_ini_string($text, true)`
pub fn parse_ini_string(text: &str) -> PArray<Value> {
    let mut out: PArray<Value> = PArray::new();
    let mut section: Option<Key> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim();
            let k = Key::from_str(name);
            out.set(k.clone(), Value::Arr(PArray::new()));
            section = Some(k);
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = parse_value(v.trim());
        let target = match &section {
            Some(s) => match out.get_mut(s) {
                Some(Value::Arr(a)) => a,
                _ => continue,
            },
            None => &mut out,
        };
        if let Some(name) = k.strip_suffix("[]") {
            let nk = Key::from_str(name);
            if !matches!(target.get(&nk), Some(Value::Arr(_))) {
                target.set(nk.clone(), Value::Arr(PArray::new()));
            }
            if let Some(Value::Arr(a)) = target.get_mut(&nk) {
                a.push(v);
            }
        } else {
            target.set(Key::from_str(k), v);
        }
    }
    out
}

fn parse_value(v: &str) -> Value {
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        return Value::Str(v[1..v.len() - 1].to_string());
    }
    let v = match v.find(';') {
        Some(p) => v[..p].trim(),
        None => v,
    };
    match v.to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" => Value::s("1"),
        "false" | "off" | "no" | "none" | "null" => Value::s(""),
        _ => Value::Str(v.to_string()),
    }
}
