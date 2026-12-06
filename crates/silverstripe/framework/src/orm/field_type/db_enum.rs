//! `SilverStripe\ORM\FieldType\DBEnum` – a string from a fixed list of values (an `enum` column),
//! validated by the OptionFieldValidator and scaffolded as a DropdownField. DBMultiEnum embeds it and
//! takes its methods through [`DBEnumTrait`].

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use crate::core::resettable::Resettable;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::form_field::{rc, FieldRc};
use crate::i18n::i18n::I18n;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::{Key, PhpValue};
use std::cell::RefCell;

/// DBEnum::class
pub const DB_ENUM: &str = "SilverStripe\\ORM\\FieldType\\DBEnum";

thread_local! {
    /// protected static array $enum_cache: [table => [name => values]]
    static ENUM_CACHE: RefCell<Vec<(String, Vec<(String, Vec<String>)>)>> = const { RefCell::new(vec![]) };
}

/// `SilverStripe\ORM\FieldType\DBEnum`: one value of a fixed list.
#[derive(Clone, Debug)]
pub struct DBEnum {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// protected array $enum
    pub enum_: Vec<PhpValue>,
    /// protected ?string $default (deprecated)
    pub default: Option<String>,
}

impl DBEnum {
    /// __construct($name = null, $enum = null, $default = 0, $options = []); Err is the
    /// InvalidArgumentException of a default that is not in the list
    pub fn new(name: Option<&str>, enum_: PhpValue, default: PhpValue, options: Vec<(String, PhpValue)>) -> Result<DBEnum, String> {
        let mut f = DBEnum::alloc(name);
        let options = f.construct_enum(enum_, default, options)?;
        f.init(db_string::construct_options(options));
        Ok(f)
    }

    /// an instance before its constructor runs
    pub fn alloc(name: Option<&str>) -> DBEnum {
        DBEnum { base: DBFieldBase::new(name), enum_: vec![], default: None }
    }

    /// the body of DBEnum::__construct() before parent::__construct(): the options with the default
    pub fn construct_enum(&mut self, enum_: PhpValue, default: PhpValue, mut options: Vec<(String, PhpValue)>) -> Result<Vec<(String, PhpValue)>, String> {
        if enum_.truthy() {
            self.set_enum(enum_);
            let list = self.enum_.clone();
            let is_int = matches!(default, PhpValue::Int(_));
            let value = if default.truthy() && !is_int {
                // If there's a default, then use it
                if list.iter().any(|v| v.loose_eq(&default)) {
                    default
                } else {
                    return Err(format!(
                        "InvalidArgumentException: Enum::__construct() The default value '{}' does not match any item in the enumeration",
                        default.to_php_string()
                    ));
                }
            } else if let PhpValue::Int(i) = default {
                // Set to specified index if given ($enum[-1] is an undefined key: null)
                if i < list.len() as i64 {
                    usize::try_from(i).ok().and_then(|i| list.get(i).cloned()).unwrap_or(PhpValue::Null)
                } else {
                    PhpValue::Null
                }
            } else {
                // Set to null if specified
                PhpValue::Null
            };
            super::db_field::set_field(&mut options, "default", value);
        }
        Ok(options)
    }
}

impl Resettable for DBEnum {
    /// reset(): clears the enum cache
    fn reset() {
        ENUM_CACHE.with(|c| c.borrow_mut().clear());
    }
}

/// DBEnum::reset()
pub fn reset() {
    <DBEnum as Resettable>::reset();
}

/// ArrayLib::valuekey() of the enum values
fn value_key(values: &[PhpValue]) -> Vec<(Key, PhpValue)> {
    values.iter().map(|v| (array_key(v), v.clone())).collect()
}

/// a value as an array key (numeric strings are int keys, null is '')
fn array_key(v: &PhpValue) -> Key {
    match v {
        PhpValue::Int(i) => Key::Int(*i),
        PhpValue::Bool(b) => Key::Int(*b as i64),
        PhpValue::Float(f) => Key::Int(*f as i64),
        PhpValue::Null => Key::Str(String::new()),
        other => Key::from_str(&other.to_php_string()),
    }
}

/// DBEnum's own methods
pub trait DBEnumTrait: DBStringTrait {
    /// The embedded DBEnum properties.
    fn db_enum(&self) -> &DBEnum;
    /// The embedded DBEnum properties, mutable.
    fn db_enum_mut(&mut self) -> &mut DBEnum;

    /// getEnum()
    fn get_enum(&self) -> Vec<PhpValue> {
        self.db_enum().enum_.clone()
    }

    /// setEnum(): a comma separated string (a trailing comma before a newline trimmed) or an array
    fn set_enum(&mut self, enum_: PhpValue) {
        let list = match enum_ {
            PhpValue::Array(a) => a.into_iter().map(|(_, v)| v).collect(),
            other => split_enum(&other.to_php_string()).into_iter().map(PhpValue::Str).collect(),
        };
        self.db_enum_mut().enum_ = list;
    }

    /// enumValues($hasEmpty = false)
    fn enum_values(&self, has_empty: bool) -> PhpValue {
        let values = value_key(&self.get_enum());
        if !has_empty {
            return PhpValue::Array(values);
        }
        // array_merge(['' => ''], …): int keys are renumbered
        let mut out = vec![(Key::Str(String::new()), PhpValue::str(""))];
        let mut next = 0;
        for (k, v) in values {
            match k {
                Key::Int(_) => {
                    out.push((Key::Int(next), v));
                    next += 1;
                }
                k => {
                    if let Some(e) = out.iter_mut().find(|(ek, _)| *ek == k) {
                        e.1 = v;
                    } else {
                        out.push((k, v));
                    }
                }
            }
        }
        PhpValue::Array(out)
    }

    /// getEnumObsolete(): the values plus those still in the table's column (cached per table and field)
    fn get_enum_obsolete(&self, sm: &mut dyn DBSchemaManager) -> Vec<PhpValue> {
        // Without a table or field specified, we can only retrieve known enum values
        let table = self.get_table().unwrap_or_default();
        let name = self.get_name();
        if table.is_empty() || name.is_empty() || name == "0" || table == "0" {
            return self.get_enum();
        }
        let values = self.get_enum().iter().map(|v| v.to_php_string()).collect();
        enum_obsolete(&table, &name, values, sm).into_iter().map(PhpValue::Str).collect()
    }

    /// formField($title = null, $name = null, $hasEmpty = false, $value = '', $emptyString = null)
    fn form_field(&self, title: Option<PhpValue>, name: Option<&str>, has_empty: bool, value: PhpValue, empty_string: Option<&str>) -> FieldRc {
        let title = title.filter(|t| t.truthy()).unwrap_or_else(|| PhpValue::Str(self.get_name()));
        let name = name.filter(|n| !n.is_empty() && *n != "0").map(String::from).unwrap_or_else(|| self.get_name());
        let mut field = DropdownField::new(&name, Some(title), self.enum_values(false), value);
        if has_empty {
            field.single_select_field.set_empty_string(empty_string.unwrap_or(""));
        }
        rc(field)
    }

    /// getDefault() (deprecated)
    fn get_default(&self) -> PhpValue {
        match &self.db_enum().default {
            Some(d) => PhpValue::Str(d.clone()),
            None => self.get_default_value(),
        }
    }

    /// setDefault() (deprecated)
    fn set_default(&mut self, default: Option<String>) {
        self.db_enum_mut().default = default.clone();
        self.set_default_value(default.map(PhpValue::Str).unwrap_or(PhpValue::Null));
    }
}

/// `preg_split('/\s*,\s*/', ltrim(preg_replace('/,\s*\n\s*$/', '', $enum)))`
pub fn split_enum(s: &str) -> Vec<String> {
    static TRAIL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static SEP: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let s = TRAIL.get_or_init(|| regex::Regex::new(r",\s*\n\s*$").unwrap()).replace(s, "");
    let s = s.trim_start_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
    SEP.get_or_init(|| regex::Regex::new(r"\s*,\s*").unwrap()).split(s).map(String::from).collect()
}

/// the cached part of DBEnum::getEnumObsolete() for a table and field: the values plus the column's
/// distinct values (`array_unique(array_merge(…))`)
pub fn enum_obsolete(table: &str, name: &str, values: Vec<String>, sm: &mut dyn DBSchemaManager) -> Vec<String> {
    // Check existing cache
    let cached = ENUM_CACHE.with(|c| {
        c.borrow().iter().find(|(t, _)| t == table).and_then(|(_, f)| f.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()))
    });
    if let Some(v) = cached.filter(|v| !v.is_empty()) {
        return v;
    }
    // Get all enum values
    let mut values = values;
    if sm.has_field(table, name) {
        for r in sm.query(&format!("SELECT DISTINCT \"{name}\" FROM \"{table}\"")) {
            let v = r.first().map(|(_, v)| if v.is_null() { String::new() } else { v.to_php_string() }).unwrap_or_default();
            if !values.contains(&v) {
                values.push(v);
            }
        }
    }
    // Cache and return
    ENUM_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let pos = match c.iter().position(|(t, _)| t == table) {
            Some(p) => p,
            None => {
                c.push((table.to_string(), vec![]));
                c.len() - 1
            }
        };
        let fields = &mut c[pos].1;
        match fields.iter_mut().find(|(n, _)| n == name) {
            Some(e) => e.1 = values.clone(),
            None => fields.push((name.to_string(), values.clone())),
        }
    });
    values
}

/// DBEnum::getFieldSpec() (`character set` / `collate` are the MySQLDatabase defaults the schema
/// manager adds)
pub fn get_field_spec<T: DBEnumTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    let enums = this.get_enum_obsolete(sm).iter().map(|v| v.to_php_string()).collect();
    FieldSpec::Arr { ty: "enum".into(), parts: Parts { datatype: "enum".into(), enums, default, ..Default::default() }, generated: None }
}

/// DBEnum::requireField()
pub fn require_field<T: DBEnumTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = match this.get_field_spec(sm) {
        Some(s) => s,
        None => get_field_spec(this, sm),
    };
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBEnum::scaffoldSearchField(): the form field with an "(Any)" empty option
pub fn scaffold_search_field<T: DBEnumTrait + ?Sized>(this: &T) -> FieldRc {
    let any = I18n::t(&format!("{DB_ENUM}.ANY"), Some("Any"), &[]);
    this.form_field(None, None, true, PhpValue::str(""), Some(&format!("({any})")))
}

/// DBEnum's arg calls (`getEnum`) and DBString's
pub fn validator_arg<T: DBEnumTrait + ?Sized>(this: &T, method: &str) -> Option<PhpValue> {
    match method {
        "getenum" => Some(PhpValue::list(this.get_enum())),
        "getnullifyempty" => Some(PhpValue::Bool(this.get_nullify_empty())),
        _ => super::db_field::parent::validator_arg(this, method),
    }
}

/// DBEnum's public methods by name (then DBString's)
pub fn call<T: DBEnumTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    Some(match method {
        "getenum" => PhpValue::list(this.get_enum()),
        "enumvalues" => this.enum_values(args.first().is_some_and(|v| v.truthy())),
        // without a table or name no database is needed
        "getenumobsolete" if this.get_table().is_none_or(|t| t.is_empty()) => PhpValue::list(this.get_enum()),
        "getdefault" => this.get_default(),
        "setenum" | "setdefault" => return None,
        _ => return db_string::call(this, method, args),
    })
}

/// DBEnum's overrides of DBField methods (with DBString's), for its subclasses
macro_rules! db_enum_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_enum::db_enum_forward!(@ $m); )* };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_enum::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_enum::get_field_spec(self, sm))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            Some($crate::orm::field_type::db_enum::DBEnumTrait::form_field(self, title, None, false, $crate::php_serialize::PhpValue::str(""), None))
        }
    };
    (@scaffold_search_field) => {
        fn scaffold_search_field(&self, _title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            Some($crate::orm::field_type::db_enum::scaffold_search_field(self))
        }
    };
    (@validator_arg) => {
        fn validator_arg(&self, method: &str) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_enum::validator_arg(self, method)
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_enum::call(self, method, args)
        }
    };
}
pub(crate) use db_enum_forward;

impl DBFieldTrait for DBEnum {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_ENUM
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_ENUM, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_enum_forward!(require_field, get_field_spec, scaffold_form_field, scaffold_search_field, validator_arg, call);
}

impl DBStringTrait for DBEnum {}

impl DBEnumTrait for DBEnum {
    fn db_enum(&self) -> &DBEnum {
        self
    }
    fn db_enum_mut(&mut self) -> &mut DBEnum {
        self
    }
}
