//! `HTMLPurifier_VarParser`: parses string representations into their corresponding native PHP
//! variable type. The base class does not do anything particularly interesting, it just
//! checks the type of the value.

pub mod flexible;
pub mod native;

use crate::php::{PArray, Value};

/// `C_STRING`
pub const C_STRING: i64 = 1;
/// `ISTRING`
pub const ISTRING: i64 = 2;
/// `TEXT`
pub const TEXT: i64 = 3;
/// `ITEXT`
pub const ITEXT: i64 = 4;
/// `C_INT`
pub const C_INT: i64 = 5;
/// `C_FLOAT`
pub const C_FLOAT: i64 = 6;
/// `C_BOOL`
pub const C_BOOL: i64 = 7;
/// `LOOKUP`
pub const LOOKUP: i64 = 8;
/// `ALIST`
pub const ALIST: i64 = 9;
/// `HASH`
pub const HASH: i64 = 10;
/// `C_MIXED`
pub const C_MIXED: i64 = 11;

/// `VarParser::$types`, in order
pub const TYPES: [(&str, i64); 11] = [
    ("string", C_STRING),
    ("istring", ISTRING),
    ("text", TEXT),
    ("itext", ITEXT),
    ("int", C_INT),
    ("float", C_FLOAT),
    ("bool", C_BOOL),
    ("lookup", LOOKUP),
    ("list", ALIST),
    ("hash", HASH),
    ("mixed", C_MIXED),
];

/// The type implementation hook (`parseImplementation()`); the base class returns the value unchanged.
pub trait ParseImplementation {
    /// the PHP class name (for errors)
    fn class_name(&self) -> &'static str;
    /// `parseImplementation($var, $type, $allow_null)`
    fn parse_implementation(&self, var: Value, type_: i64, allow_null: bool) -> Value {
        let _ = (type_, allow_null);
        var
    }
}

/// `HTMLPurifier_VarParser` (the base class, which only checks types)
#[derive(Clone, Copy, Debug, Default)]
pub struct VarParser;

impl ParseImplementation for VarParser {
    fn class_name(&self) -> &'static str {
        "HTMLPurifier_VarParser"
    }
}

impl VarParser {
    /// the type id for a type name (`VarParser::$types[$type]`)
    pub fn type_id(name: &str) -> Option<i64> {
        TYPES.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
    }
    /// `getTypeName($type)`
    pub fn get_type_name(t: i64) -> &'static str {
        TYPES.iter().find(|(_, x)| *x == t).map(|(n, _)| *n).unwrap_or("unknown")
    }
    /// `isset(VarParser::$stringTypes[$type])`
    pub fn is_string_type(t: i64) -> bool {
        matches!(t, C_STRING | ISTRING | TEXT | ITEXT)
    }
}

/// `VarParser::parse($var, $type, $allow_null)` with the implementation `imp` (final in PHP);
/// throws HTMLPurifier_VarParserException for invalid values
pub fn parse(imp: &dyn ParseImplementation, var: Value, type_: i64, allow_null: bool) -> Value {
    let var = imp.parse_implementation(var, type_, allow_null);
    if allow_null && var.is_null() {
        return Value::Null;
    }
    match type_ {
        C_STRING | ISTRING | TEXT | ITEXT => {
            if let Value::Str(s) = var {
                if type_ == ISTRING || type_ == ITEXT {
                    return Value::Str(crate::php::strtolower(&s));
                }
                return Value::Str(s);
            }
        }
        C_INT => {
            if let Value::Int(_) = var {
                return var;
            }
        }
        C_FLOAT => {
            if let Value::Float(_) = var {
                return var;
            }
        }
        C_BOOL => {
            if let Value::Bool(_) = var {
                return var;
            }
        }
        LOOKUP | ALIST | HASH => {
            if let Value::Arr(a) = &var {
                if type_ == LOOKUP {
                    for v in a.values() {
                        if *v != Value::Bool(true) {
                            error("Lookup table contains value other than true");
                        }
                    }
                } else if type_ == ALIST {
                    let keys: Vec<_> = a.keys().cloned().collect();
                    if !keys.iter().enumerate().all(|(i, k)| *k == crate::php::Key::I(i as i64)) {
                        error("Indices for list are not uniform");
                    }
                }
                return var;
            }
        }
        C_MIXED => return var,
        _ => error_inconsistent(imp.class_name(), type_),
    }
    error_generic(&var, type_)
}

/// `error($msg)`
pub fn error(msg: &str) -> ! {
    crate::var_parser_exception::throw(msg)
}

/// `errorInconsistent($class, $type)`
pub fn error_inconsistent(class: &str, t: i64) -> ! {
    crate::exception::throw(format!("Inconsistency in {class}: {} not implemented", VarParser::get_type_name(t)))
}

/// `errorGeneric($var, $type)`
pub fn error_generic(var: &Value, t: i64) -> ! {
    error(&format!("Expected type {}, got {}", VarParser::get_type_name(t), var.gettype()))
}

/// an empty PHP array value
pub fn empty_array() -> Value {
    Value::Arr(PArray::new())
}
