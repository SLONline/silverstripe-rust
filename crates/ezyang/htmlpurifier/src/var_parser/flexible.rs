//! `HTMLPurifier_VarParser_Flexible`: performs safe variable parsing based on types which can be used by
//! users. This may not be able to represent all possible data inputs, however.

use crate::php::{self, Key, Level, PArray, Value};
use crate::var_parser::{self, ParseImplementation, ALIST, C_BOOL, C_FLOAT, C_INT, C_MIXED, C_STRING, HASH, ISTRING, ITEXT, LOOKUP, TEXT};

/// `HTMLPurifier_VarParser_Flexible`
#[derive(Clone, Copy, Debug, Default)]
pub struct Flexible;

impl ParseImplementation for Flexible {
    fn class_name(&self) -> &'static str {
        "HTMLPurifier_VarParser_Flexible"
    }
    fn parse_implementation(&self, var: Value, type_: i64, allow_null: bool) -> Value {
        if allow_null && var.is_null() {
            return Value::Null;
        }
        match type_ {
            C_MIXED | ISTRING | C_STRING | TEXT | ITEXT => var,
            C_INT => {
                if let Value::Str(s) = &var {
                    if php::ctype_digit(s) {
                        return Value::Int(php::to_int(s));
                    }
                }
                var
            }
            C_FLOAT => {
                match &var {
                    Value::Str(s) if php::is_numeric(s) => Value::Float(php::to_float(s)),
                    Value::Int(i) => Value::Float(*i as f64),
                    _ => var,
                }
            }
            C_BOOL => {
                match &var {
                    Value::Int(0) => Value::Bool(false),
                    Value::Int(1) => Value::Bool(true),
                    Value::Str(s) => {
                        // loose == against 'on', 'true', '1' (numeric strings compare numerically)
                        if s == "on" || s == "true" || loose_eq_num(s, 1.0) {
                            Value::Bool(true)
                        } else if s == "off" || s == "false" || loose_eq_num(s, 0.0) {
                            Value::Bool(false)
                        } else {
                            crate::var_parser_exception::throw(format!("Unrecognized value '{s}' for {type_}"))
                        }
                    }
                    _ => var,
                }
            }
            ALIST | HASH | LOOKUP => {
                let mut var = var;
                if let Value::Str(s) = &var {
                    if s.is_empty() {
                        return Value::Arr(PArray::new());
                    }
                    let parts: Vec<String> = if !s.contains('\n') && !s.contains('\r') {
                        s.split(',').map(|x| php::trim(x).to_string()).collect()
                    } else {
                        split_commas_newlines(s).into_iter().map(|x| php::trim(&x).to_string()).collect()
                    };
                    if type_ == HASH {
                        let mut nvar = PArray::new();
                        for keypair in parts {
                            let mut c = keypair.splitn(2, ':');
                            let k = c.next().unwrap_or("");
                            let Some(v) = c.next() else { continue };
                            nvar.set(Key::from_str(php::trim(k)), Value::Str(php::trim(v).to_string()));
                        }
                        var = Value::Arr(nvar);
                    } else {
                        var = Value::Arr(PArray::from_list(parts.into_iter().map(Value::Str)));
                    }
                }
                let Value::Arr(a) = var else {
                    var_parser::error_generic(&var, type_)
                };
                let uniform = a.keys().enumerate().all(|(i, k)| *k == Key::I(i as i64));
                if uniform {
                    if type_ == ALIST {
                        return Value::Arr(a);
                    } else if type_ == LOOKUP {
                        let mut new = PArray::new();
                        for v in a.values() {
                            new.set(lookup_key(v), Value::Bool(true));
                        }
                        return Value::Arr(new);
                    } else {
                        var_parser::error_generic(&Value::Arr(a), type_)
                    }
                }
                if type_ == ALIST {
                    php::trigger_error("Array list did not have consecutive integer indexes", Level::UserWarning);
                    return Value::Arr(a.values_list());
                }
                let mut a = a;
                if type_ == LOOKUP {
                    let keys: Vec<Key> = a.keys().cloned().collect();
                    for key in keys {
                        if a.get(&key) != Some(&Value::Bool(true)) {
                            php::trigger_error(
                                format!(
                                    "Lookup array has non-true value at key '{key}'; maybe your input array was not indexed numerically"
                                ),
                                Level::UserWarning,
                            );
                        }
                        a.set(key, Value::Bool(true));
                    }
                }
                Value::Arr(a)
            }
            _ => var_parser::error_inconsistent("HTMLPurifier_VarParser_Flexible", type_),
        }
    }
}

/// `$s == 1` / `$s == 0` for a string in PHP 8 (numeric strings compare as numbers)
fn loose_eq_num(s: &str, n: f64) -> bool {
    php::is_numeric(s) && php::to_float(s) == n
}

/// the key PHP uses for a lookup value `$new[$key] = true`
fn lookup_key(v: &Value) -> Key {
    match v {
        Value::Int(i) => Key::I(*i),
        Value::Bool(b) => Key::I(*b as i64),
        Value::Float(f) => Key::I(php::float_to_int(*f)),
        Value::Null => Key::S(String::new()),
        other => Key::from_str(&other.to_php_string()),
    }
}

/// `preg_split('/(,|[\n\r]+)/', $var)`
fn split_commas_newlines(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ',' {
            out.push(std::mem::take(&mut cur));
        } else if c == '\n' || c == '\r' {
            while matches!(chars.peek(), Some('\n') | Some('\r')) {
                chars.next();
            }
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    out.push(cur);
    out
}
