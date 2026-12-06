//! SilverStripe\Core\ClassInfo – class lookups over the ClassManifest and Injector class specs.

use serde_json::{Map, Value};

use crate::manifest::class_manifest::ClassManifest;

/// CacheInterface.ClassInfo `tableList_*`: the lower-cased table names of the database
static TABLE_LIST: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// `SilverStripe\Core\ClassInfo`: static class lookups (subclasses, ancestry, implementors, tables).
pub struct ClassInfo;

impl ClassInfo {
    /// ClassInfo::subclassesFor(): the class (when `include_base`) and its descendants in manifest order
    pub fn subclasses_for(class: &str, include_base: bool) -> Vec<String> {
        let m = ClassManifest::inst();
        let Some(name) = m.class_name(class) else { return vec![] };
        let mut out = vec![];
        if include_base {
            out.push(name.to_string());
        }
        out.extend(m.get_descendants_of(class));
        out
    }

    /// ClassInfo::class_name()
    pub fn class_name(class: &str) -> String {
        ClassManifest::inst().class_name(class).map(|s| s.to_string()).unwrap_or_else(|| class.to_string())
    }

    /// ClassInfo::exists()
    pub fn exists(class: &str) -> bool {
        ClassManifest::inst().has_class(class)
    }

    /// ClassInfo::ancestry(): the class and its parents, root first (lower-cased class => class)
    pub fn ancestry(class: &str) -> Vec<(String, String)> {
        let m = ClassManifest::inst();
        let mut out = vec![];
        let mut current = Some(Self::class_name(class));
        while let Some(c) = current {
            current = m.get_parent_class(&c).map(|p| m.class_name(p).unwrap_or(p).to_string());
            out.push((c.to_lowercase(), c));
        }
        out.reverse();
        out
    }

    /// ClassInfo::shortName()
    pub fn short_name(class: &str) -> String {
        class.rsplit('\\').next().unwrap_or(class).to_string()
    }

    /// ClassInfo::classImplements() over the manifest's direct implementors
    pub fn implementors_of(interface: &str) -> Vec<String> {
        ClassManifest::inst().get_implementors_of(interface)
    }

    /// allClasses(): every class of the manifest, in the order the files were found
    pub fn all_classes() -> Vec<String> {
        ClassManifest::inst().get_class_names()
    }

    /// hasTable($tableName): the table is in the (cached) table list of the database
    pub fn has_table(db: &crate::orm::DataStore, table_name: &str) -> bool {
        use crate::orm::connect::db_schema_manager::DBSchemaManager;
        if table_name.is_empty() || table_name == "0" {
            return false;
        }
        let mut cache = TABLE_LIST.lock().unwrap();
        if cache.as_ref().is_none_or(|l| l.is_empty()) {
            let list = crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager::new(db).table_list();
            // Cache the list of all table names to reduce on DB traffic
            *cache = Some(list.into_iter().map(|(lower, _)| lower).collect());
        }
        cache.as_ref().is_some_and(|l| l.contains(&table_name.to_lowercase()))
    }

    /// reset_db_cache(): forget the cached table list
    pub fn reset_db_cache() {
        *TABLE_LIST.lock().unwrap() = None;
    }

    /// flush()
    pub fn flush() {
        Self::reset_db_cache();
    }

    /// getValidSubClasses($class, $includeUnbacked): the subclasses, or with `include_unbacked` the
    /// ClassName enum of the class's table
    pub fn get_valid_sub_classes(db: &crate::orm::DataStore, class: &str, include_unbacked: bool) -> Vec<String> {
        if !Self::exists(class) {
            return vec![];
        }
        let class = Self::class_name(class);
        if include_unbacked {
            let table = crate::orm::data_object_schema::DataObjectSchema::table_name(&class);
            return crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager::new(db).enum_values_for_field(&table, "ClassName");
        }
        Self::subclasses_for(&class, true)
    }

    /// dataClassesFor($nameOrObject): the ancestors and subclasses that have a table
    pub fn data_classes_for(class: &str) -> Vec<String> {
        if !Self::exists(class) {
            return vec![];
        }
        // Get all classes
        let class = Self::class_name(class);
        let mut classes: Vec<String> = Self::ancestry(&class).into_iter().map(|(_, c)| c).collect();
        for c in Self::subclasses_for(&class, true) {
            if !classes.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
                classes.push(c);
            }
        }
        // Filter by table
        classes.into_iter().filter(|c| crate::orm::data_object_schema::DataObjectSchema::class_has_table(c)).collect()
    }

    /// classImplements($className, $interfaceName)
    pub fn class_implements(class_name: &str, interface_name: &str) -> bool {
        Self::implementors_of(interface_name).iter().any(|c| c.eq_ignore_ascii_case(class_name))
    }

    /// classes_for_file($filePath): the classes declared in the file
    pub fn classes_for_file(file_path: &str) -> Vec<String> {
        let abs = crate::core::convert::slashes(&crate::control::director::Director::get_abs_file(file_path), "/", true);
        Self::classes_matching(|path| path.eq_ignore_ascii_case(&abs))
    }

    /// classes_for_folder($folderPath): the classes declared in files under the folder
    pub fn classes_for_folder(folder_path: &str) -> Vec<String> {
        let abs = crate::core::convert::slashes(&crate::control::director::Director::get_abs_file(folder_path), "/", true).to_lowercase();
        Self::classes_matching(|path| path.to_lowercase().starts_with(&abs))
    }

    fn classes_matching(matches: impl Fn(&str) -> bool) -> Vec<String> {
        let m = ClassManifest::inst();
        m.get_class_names()
            .into_iter()
            .filter(|c| {
                m.get_item_path(c).is_some_and(|p| matches(&crate::core::convert::slashes(&p.to_string_lossy(), "/", true)))
            })
            .collect()
    }

    /// classesWithExtension($extensionClass, $baseClassOrObject, $includeBaseClass): the subclasses
    /// (and the base class) with the extension applied
    pub fn classes_with_extension(extension_class: &str, base_class: &str, include_base_class: bool) -> Vec<String> {
        // get class names
        let base_class = Self::class_name(base_class);
        // get a list of all subclasses for a given class
        let mut classes = Self::subclasses_for(&base_class, include_base_class);
        // include the base class if required
        if include_base_class && !classes.iter().any(|c| c.eq_ignore_ascii_case(&base_class)) {
            classes.insert(0, base_class.clone());
        }
        // only keep classes with the Extension applied
        classes.retain(|c| crate::orm::data_object_schema::DataObjectSchema::has_extension(c, extension_class));
        classes
    }

    /// ClassInfo::parse_class_spec(): `Class(arg, 'arg', ['k' => v])` → (class, args). Arguments are PHP
    /// literals: strings, numbers, true/false/null and arrays (`[...]` / `array(...)`, with `=>` keys).
    pub fn parse_class_spec(spec: &str) -> (String, Vec<Value>) {
        let spec = spec.trim();
        let Some(open) = spec.find('(') else { return (spec.to_string(), vec![]) };
        let class = spec[..open].trim().to_string();
        let mut p = SpecParser { s: spec.as_bytes(), i: open + 1 };
        let args = p.list(b')');
        (class, args.into_iter().map(|(_, v)| v).collect())
    }

    /// has_method_from($class, $method, $compclass): `$class::$method` is declared in `$compclass`
    /// (the declaring class from reflection, cached per lower-cased class and method)
    pub fn has_method_from(class: &str, method: &str, compclass: &str) -> bool {
        let (l_class, l_method) = (class.to_lowercase(), method.to_lowercase());
        let mut cache = CACHE_METHODS.lock().unwrap();
        let declaring = cache
            .entry(l_class)
            .or_default()
            .entry(l_method)
            .or_insert_with(|| super::class_reflection::find_method(class, method).map(|m| m.declaring_class))
            .clone();
        declaring.unwrap_or_default().to_lowercase() == compclass.to_lowercase()
    }

    /// hasMethod($object, $method) of a class name: method_exists() (`$object->hasMethod()` is not
    /// reachable on a string)
    pub fn has_method(class: &str, method: &str) -> bool {
        if class.is_empty() || class == "0" {
            return false;
        }
        super::class_reflection::method_exists(class, method)
    }

    /// hasMethod($object, $method) of an object: method_exists(), else its own hasMethod() (the
    /// CustomMethods of the object)
    pub fn has_method_object(object: &dyn super::custom_methods::MethodObject, method: &str) -> bool {
        if super::class_reflection::method_exists(&object.class(), method) {
            return true;
        }
        super::class_reflection::method_exists(&object.class(), "hasMethod") && super::custom_methods::CustomMethods::has_method(object, method)
    }
}

/// private static $_cache_methods: lower class => lower method => declaring class (false: none)
static CACHE_METHODS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, std::collections::HashMap<String, Option<String>>>>> =
    std::sync::LazyLock::new(Default::default);

impl super::flushable::Flushable for ClassInfo {
    fn flush() {
        ClassInfo::flush()
    }
}

/// stripcslashes(): C-style escapes (\n, \t, \xHH, octal, \\ …) of a double quoted literal
fn stripcslashes(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'\\' || i + 1 >= b.len() {
            out.push(b[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = b[i];
        match c {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'a' => out.push(7),
            b'v' => out.push(11),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'x' if i + 1 < b.len() && b[i + 1].is_ascii_hexdigit() => {
                let mut j = i + 1;
                let mut v = 0u32;
                while j < b.len() && j < i + 3 && b[j].is_ascii_hexdigit() {
                    v = v * 16 + (b[j] as char).to_digit(16).unwrap();
                    j += 1;
                }
                out.push(v as u8);
                i = j;
                continue;
            }
            b'0'..=b'7' => {
                let mut j = i;
                let mut v = 0u32;
                while j < b.len() && j < i + 3 && (b'0'..=b'7').contains(&b[j]) {
                    v = v * 8 + (b[j] - b'0') as u32;
                    j += 1;
                }
                out.push(v as u8);
                i = j;
                continue;
            }
            _ => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct SpecParser<'a> {
    s: &'a [u8],
    i: usize,
}

impl SpecParser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    /// items until `close`, each optionally `key => value`
    fn list(&mut self, close: u8) -> Vec<(Option<Value>, Value)> {
        let mut out = vec![];
        loop {
            self.ws();
            if self.i >= self.s.len() {
                break;
            }
            if self.s[self.i] == close {
                self.i += 1;
                break;
            }
            if self.s[self.i] == b',' {
                self.i += 1;
                continue;
            }
            let v = self.value();
            self.ws();
            if self.s[self.i..].starts_with(b"=>") {
                self.i += 2;
                let val = self.value();
                out.push((Some(v), val));
            } else {
                out.push((None, v));
            }
        }
        out
    }

    fn array(&mut self, close: u8) -> Value {
        let items = self.list(close);
        if items.iter().all(|(k, _)| k.is_none()) {
            return Value::Array(items.into_iter().map(|(_, v)| v).collect());
        }
        let mut m = Map::new();
        let mut next = 0i64;
        for (k, v) in items {
            let key = match k {
                Some(Value::String(s)) => s,
                Some(Value::Number(n)) => {
                    next = n.as_i64().unwrap_or(next) + 1;
                    n.to_string()
                }
                Some(other) => other.to_string(),
                None => {
                    next += 1;
                    (next - 1).to_string()
                }
            };
            m.insert(key, v);
        }
        Value::Object(m)
    }

    fn value(&mut self) -> Value {
        self.ws();
        let c = self.s[self.i];
        match c {
            b'\'' => {
                // single quoted: only \\ and \' are escapes
                let mut out = Vec::new();
                self.i += 1;
                while self.i < self.s.len() && self.s[self.i] != b'\'' {
                    if self.s[self.i] == b'\\' && matches!(self.s.get(self.i + 1), Some(b'\\') | Some(b'\'')) {
                        self.i += 1;
                    }
                    out.push(self.s[self.i]);
                    self.i += 1;
                }
                self.i += 1;
                Value::String(String::from_utf8_lossy(&out).into_owned())
            }
            b'"' => {
                // double quoted: stripcslashes()
                let start = self.i + 1;
                self.i += 1;
                while self.i < self.s.len() && self.s[self.i] != b'"' {
                    if self.s[self.i] == b'\\' {
                        self.i += 1;
                    }
                    self.i += 1;
                }
                let raw = String::from_utf8_lossy(&self.s[start..self.i]).into_owned();
                self.i += 1;
                Value::String(stripcslashes(&raw))
            }
            b'[' => {
                self.i += 1;
                self.array(b']')
            }
            _ => {
                let start = self.i;
                while self.i < self.s.len() && !matches!(self.s[self.i], b',' | b')' | b']' | b'(' | b'=') && !self.s[self.i].is_ascii_whitespace() {
                    self.i += 1;
                }
                let word = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                if word.eq_ignore_ascii_case("array") {
                    self.ws();
                    self.i += 1; // (
                    return self.array(b')');
                }
                match word.to_lowercase().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    "null" => Value::Null,
                    _ => {
                        if let Ok(i) = word.parse::<i64>() {
                            Value::from(i)
                        } else if let Ok(f) = word.parse::<f64>() {
                            Value::from(f)
                        } else {
                            Value::String(word.to_string())
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_specs() {
        let (c, a) = ClassInfo::parse_class_spec("Enum('Anyone, LoggedInUsers', 'Inherit')");
        assert_eq!(c, "Enum");
        assert_eq!(a, vec![Value::from("Anyone, LoggedInUsers"), Value::from("Inherit")]);
        let (c, a) = ClassInfo::parse_class_spec("DBClassName('SilverStripe\\\\ORM\\\\DataObject', ['index' => false])");
        assert_eq!(c, "DBClassName");
        assert_eq!(a[0], Value::from("SilverStripe\\ORM\\DataObject"));
        assert_eq!(a[1]["index"], Value::Bool(false));
        let (_, a) = ClassInfo::parse_class_spec("Generated(\n \"Boolean\",\n \"CASE WHEN \\\"ClassName\\\"='A\\\\\\\\B' THEN 1 ELSE 0 END\",\n \"STORED\"\n)");
        assert_eq!(a[1], Value::from("CASE WHEN \"ClassName\"='A\\\\B' THEN 1 ELSE 0 END"));
        let (c, a) = ClassInfo::parse_class_spec("Varchar");
        assert_eq!((c.as_str(), a.len()), ("Varchar", 0));
        let (_, a) = ClassInfo::parse_class_spec("Decimal(9,2,1.5)");
        assert_eq!(a, vec![Value::from(9), Value::from(2), Value::from(1.5)]);
    }

    #[test]
    fn has_method_from_and_has_method() {
        assert!(ClassInfo::has_method_from("SilverStripe\\Security\\Member", "write", "SilverStripe\\ORM\\DataObject"));
        assert!(!ClassInfo::has_method_from("SilverStripe\\Security\\Member", "write", "SilverStripe\\Security\\Member"));
        assert!(ClassInfo::has_method_from("SilverStripe\\Security\\Member", "getName", "silverstripe\\security\\member"));
        // PHP: a missing method compares "" with the comparison class
        assert!(ClassInfo::has_method_from("SilverStripe\\Security\\Member", "nope", ""));
        assert!(ClassInfo::has_method("SilverStripe\\Security\\Member", "getname"));
        assert!(!ClassInfo::has_method("", "getName"));
    }
}
