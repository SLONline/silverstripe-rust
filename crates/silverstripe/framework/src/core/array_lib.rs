//! `SilverStripe\Core\ArrayLib` – array helpers over PHP arrays (PhpValue::Array)

use crate::php_serialize::{Key, PhpValue};

/// `SilverStripe\Core\ArrayLib`: static helpers over PHP arrays (`PhpValue::Array`).
pub struct ArrayLib;

/// A value used as an array key (string/int/bool/float/null key casting)
fn key_of(v: &PhpValue) -> Key {
    match v {
        PhpValue::Int(i) => Key::Int(*i),
        PhpValue::Bool(b) => Key::Int(*b as i64),
        PhpValue::Float(f) => Key::Int(f.trunc() as i64),
        PhpValue::Null => Key::Str(String::new()),
        other => Key::from_str(&other.to_php_string()),
    }
}

fn is_scalar(v: &PhpValue) -> bool {
    matches!(v, PhpValue::Bool(_) | PhpValue::Int(_) | PhpValue::Float(_) | PhpValue::Str(_))
}

impl ArrayLib {
    /// invert(): `$result[$row][$column] = $cell`
    pub fn invert(arr: &PhpValue) -> PhpValue {
        let mut result = PhpValue::arr();
        if !arr.truthy() {
            return result;
        }
        for (col, column) in arr.entries() {
            for (row, cell) in column.entries() {
                let mut inner = match result.entries().iter().find(|(k, _)| k == row) {
                    Some((_, v)) => v.clone(),
                    None => PhpValue::arr(),
                };
                inner.set_key(col.clone(), cell.clone());
                result.set_key(row.clone(), inner);
            }
        }
        result
    }

    /// valuekey(): array_combine($arr, $arr)
    pub fn valuekey(arr: &PhpValue) -> PhpValue {
        let mut out = PhpValue::arr();
        for (_, v) in arr.entries() {
            out.set_key(key_of(v), v.clone());
        }
        out
    }

    /// array_values_recursive()
    pub fn array_values_recursive(array: &PhpValue) -> PhpValue {
        Self::flatten(array, false)
    }

    /// filter_keys(): keeps the keys found (loosely) in `$keys`
    pub fn filter_keys(arr: &PhpValue, keys: &[PhpValue]) -> PhpValue {
        PhpValue::Array(arr.entries().iter().filter(|(k, _)| k.to_value().in_array(keys, false)).cloned().collect())
    }

    /// is_associative(): a non-empty array that is not a list 0..n
    pub fn is_associative(array: &PhpValue) -> bool {
        array.is_array()
            && array.count() > 0
            && array.entries().iter().enumerate().any(|(i, (k, _))| *k != Key::Int(i as i64))
    }

    /// in_array_recursive()
    pub fn in_array_recursive(needle: &PhpValue, haystack: &PhpValue, strict: bool) -> bool {
        if !haystack.is_array() {
            return false;
        }
        if needle.in_array(&haystack.values(), strict) {
            return true;
        }
        haystack.entries().iter().any(|(_, v)| Self::in_array_recursive(needle, v, strict))
    }

    /// array_map_recursive(): keys are kept (array_map() with one array)
    pub fn array_map_recursive(f: &dyn Fn(&PhpValue) -> PhpValue, array: &PhpValue) -> PhpValue {
        PhpValue::Array(
            array
                .entries()
                .iter()
                .map(|(k, v)| (k.clone(), if v.is_array() { Self::array_map_recursive(f, v) } else { f(v) }))
                .collect(),
        )
    }

    /// array_merge_recursive(): later values overwrite, nested arrays are merged; a non array
    /// argument gives `[]` (with a warning in PHP)
    pub fn array_merge_recursive(arrays: &[&PhpValue]) -> PhpValue {
        if arrays.len() == 1 {
            return arrays[0].clone();
        }
        let mut merged = PhpValue::arr();
        for array in arrays {
            if !array.is_array() {
                return PhpValue::arr();
            }
            for (key, value) in array.entries() {
                let existing = merged.entries().iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
                match existing {
                    Some(old) if value.is_array() && old.is_array() => {
                        merged.set_key(key.clone(), Self::array_merge_recursive(&[&old, value]));
                    }
                    _ => merged.set_key(key.clone(), value.clone()),
                }
            }
        }
        merged
    }

    /// flatten(): the scalar leaves, keyed by their own key or appended
    pub fn flatten(array: &PhpValue, preserve_keys: bool) -> PhpValue {
        let mut out = PhpValue::arr();
        Self::flatten_into(array, preserve_keys, &mut out);
        out
    }

    fn flatten_into(array: &PhpValue, preserve_keys: bool, out: &mut PhpValue) {
        for (k, v) in array.entries() {
            if v.is_array() {
                Self::flatten_into(v, preserve_keys, out);
            } else if !is_scalar(v) {
                // null and objects are skipped
            } else if preserve_keys {
                out.set_key(k.clone(), v.clone());
            } else {
                out.push(v.clone());
            }
        }
    }

    /// iterateVolatile(): visits every key once, also keys added while iterating; a key removed
    /// before its turn is skipped. The callback may change the list.
    pub fn iterate_volatile(list: &mut PhpValue, mut f: impl FnMut(&mut PhpValue, &Key, PhpValue)) {
        let mut iterated: Vec<Key> = vec![];
        loop {
            let items: Vec<Key> = list.entries().iter().map(|(k, _)| k.clone()).filter(|k| !iterated.contains(k)).collect();
            if items.is_empty() {
                break;
            }
            for key in items {
                let value = list.entries().iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone());
                if let Some(value) = value {
                    iterated.push(key.clone());
                    f(list, &key, value);
                }
            }
        }
    }

    /// shuffleAssociative(): the same pairs in a random order
    pub fn shuffle_associative(array: &mut PhpValue) {
        if let PhpValue::Array(a) = array {
            for i in (1..a.len()).rev() {
                let r = crate::php_hash::random_bytes(8);
                let j = (u64::from_le_bytes(r.try_into().unwrap()) % (i as u64 + 1)) as usize;
                a.swap(i, j);
            }
        }
    }

    /// insertBefore()
    pub fn insert_before(array: &PhpValue, insert: PhpValue, before: &PhpValue, strict: bool, splat: bool) -> Result<PhpValue, String> {
        Self::insert_relative(array, insert, before, strict, splat, 0)
    }

    /// insertAfter()
    pub fn insert_after(array: &PhpValue, insert: PhpValue, after: &PhpValue, strict: bool, splat: bool) -> Result<PhpValue, String> {
        Self::insert_relative(array, insert, after, strict, splat, 1)
    }

    fn insert_relative(array: &PhpValue, insert: PhpValue, needle: &PhpValue, strict: bool, splat: bool, offset: usize) -> Result<PhpValue, String> {
        if splat && !insert.is_array() {
            return Err(format!("$insert must be an array when $splatInsertArray is true. Got {}", gettype(&insert)));
        }
        let values = array.values();
        let pos = values.iter().position(|v| if strict { v.strict_eq(needle) } else { v.loose_eq(needle) });
        let list = PhpValue::list(values.clone());
        Ok(match pos {
            None => Self::insert_into_array(list, insert, splat),
            Some(p) => {
                let p = p + offset;
                let head = PhpValue::list(values[..p].to_vec());
                let head = Self::insert_into_array(head, insert, splat);
                head.merge(&PhpValue::list(values[p..].to_vec()))
            }
        })
    }

    fn insert_into_array(mut array: PhpValue, insert: PhpValue, splat: bool) -> PhpValue {
        if splat {
            array.merge(&insert)
        } else {
            array.push(insert);
            array
        }
    }
}

/// gettype()
fn gettype(v: &PhpValue) -> &'static str {
    match v {
        PhpValue::Null => "NULL",
        PhpValue::Bool(_) => "boolean",
        PhpValue::Int(_) => "integer",
        PhpValue::Float(_) => "double",
        PhpValue::Str(_) => "string",
        PhpValue::Array(_) => "array",
        PhpValue::Object(..) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> PhpValue {
        PhpValue::str(x)
    }

    #[test]
    fn array_lib_like_php() {
        let m = PhpValue::assoc(vec![
            ("a", PhpValue::assoc(vec![("x", PhpValue::Int(1)), ("y", PhpValue::Int(2))])),
            ("b", PhpValue::assoc(vec![("x", PhpValue::Int(3))])),
        ]);
        assert_eq!(ArrayLib::invert(&m).json_encode(), r#"{"x":{"a":1,"b":3},"y":{"a":2}}"#);
        assert_eq!(ArrayLib::valuekey(&PhpValue::list(vec![s("a"), s("1"), PhpValue::Int(2)])).json_encode(), r#"{"a":"a","1":"1","2":2}"#);
        let nested = PhpValue::assoc(vec![("a", PhpValue::Int(1)), ("b", PhpValue::assoc(vec![("a", PhpValue::Int(2)), ("c", PhpValue::Null)]))]);
        assert_eq!(ArrayLib::flatten(&nested, true).json_encode(), r#"{"a":2}"#);
        assert_eq!(ArrayLib::flatten(&nested, false).json_encode(), "[1,2]");
        assert!(ArrayLib::is_associative(&nested));
        assert!(!ArrayLib::is_associative(&PhpValue::list(vec![s("a")])));
        assert!(ArrayLib::in_array_recursive(&PhpValue::Int(2), &nested, false));
        assert_eq!(ArrayLib::filter_keys(&nested, &[s("b")]).json_encode(), r#"{"b":{"a":2,"c":null}}"#);
        let a = PhpValue::assoc(vec![("k", PhpValue::assoc(vec![("x", PhpValue::Int(1)), ("y", PhpValue::Int(1))])), ("z", PhpValue::Int(0))]);
        let b = PhpValue::assoc(vec![("k", PhpValue::assoc(vec![("y", PhpValue::Int(2))])), ("z", PhpValue::Int(5))]);
        assert_eq!(ArrayLib::array_merge_recursive(&[&a, &b]).json_encode(), r#"{"k":{"x":1,"y":2},"z":5}"#);
        let l = PhpValue::list(vec![s("a"), s("b"), s("c")]);
        assert_eq!(ArrayLib::insert_before(&l, s("X"), &s("b"), false, false).unwrap().json_encode(), r#"["a","X","b","c"]"#);
        assert_eq!(ArrayLib::insert_after(&l, PhpValue::list(vec![s("X"), s("Y")]), &s("b"), false, true).unwrap().json_encode(), r#"["a","b","X","Y","c"]"#);
        assert_eq!(ArrayLib::insert_after(&l, s("X"), &s("q"), false, false).unwrap().json_encode(), r#"["a","b","c","X"]"#);
        let mut v = PhpValue::list(vec![PhpValue::Int(1)]);
        let mut seen = vec![];
        ArrayLib::iterate_volatile(&mut v, |list, _k, val| {
            seen.push(val.clone());
            if val == PhpValue::Int(1) {
                list.push(PhpValue::Int(2));
            }
        });
        assert_eq!(seen, vec![PhpValue::Int(1), PhpValue::Int(2)]);
    }
}
