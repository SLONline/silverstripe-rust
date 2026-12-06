//! DBField and its subclasses as used by DataObject::write(): `exists()`, `prepValueForDB()`,
//! `nullValue()`, `writeToManipulation()` and the field validators run by DataObject::validate().
//! One enum variant per PHP DBField subclass; the methods dispatch like PHP's overrides.

use super::db_date::{parse_date, DateKind};
use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;

/// The DBField subclass a `DBField` value was created as (from the spec's class name).
#[derive(Clone, Debug, PartialEq)]
pub enum FieldClass {
    /// DBPrimaryKey
    PrimaryKey,
    /// DBForeignKey
    ForeignKey,
    /// DBInt
    Int,
    /// DBBigInt
    BigInt,
    /// DBYear
    Year,
    /// DBBoolean
    Boolean,
    /// DBDecimal
    Decimal,
    /// DBCurrency
    Currency,
    /// DBPercentage
    Percentage,
    /// DBFloat
    Float,
    /// DBDouble
    Double,
    /// DBVarchar (also DBClassNameVarchar) with its size
    Varchar(usize),
    /// DBText
    Text,
    /// DBHTMLText (also DBHTMLFragment)
    HTMLText,
    /// DBHTMLVarchar with its size
    HTMLVarchar(usize),
    /// DBEnum with its values
    Enum(Vec<String>),
    /// DBMultiEnum with its values
    MultiEnum(Vec<String>),
    /// DBEmail (like DBUrl, DBIp and DBLocale a Varchar(255) with a format validator)
    Email,
    /// DBUrl
    Url,
    /// DBIp
    Ip,
    /// DBLocale
    Locale,
    /// DBClassName
    ClassName,
    /// DBDatetime
    Datetime,
    /// DBDate
    Date,
    /// DBTime
    Time,
    /// any other DBField subclass – treated as DBField
    Other(String),
}

/// A lightweight DBField instance used by DataObject::write() and validate(): the field's name, class and value.
pub struct DBField {
    /// The field (column) name.
    pub name: String,
    /// The DBField subclass.
    pub class: FieldClass,
    /// The current value.
    pub value: PhpValue,
    /// DBString options['nullifyEmpty']
    pub nullify_empty: bool,
    /// the spec's constructor arguments (`Decimal(5,2)` → `5,2`)
    pub args: String,
}

/// split `Varchar(255)` into ("Varchar", "255")
fn parse_spec(spec: &str) -> (&str, &str) {
    match spec.find('(') {
        Some(i) => (&spec[..i], spec[i + 1..].trim_end_matches(')')),
        None => (spec, ""),
    }
}

fn enum_values(args: &str) -> Vec<String> {
    // Enum("A,B,C", "A") or Enum(['A','B'])
    let first = args.trim().trim_start_matches('[');
    let q = first.chars().next().unwrap_or('"');
    let list = first.trim_start_matches(['"', '\'']);
    let end = list.find(q).unwrap_or(list.len());
    list[..end].split(',').map(|s| s.trim().to_string()).collect()
}

impl DBField {
    /// DBField::create_field($spec, $value, $name)
    pub fn create_field(spec: &str, value: PhpValue, name: &str) -> DBField {
        let (class, args) = parse_spec(spec);
        let size = args.split(',').next().and_then(|s| s.trim().parse().ok()).unwrap_or(255);
        let class = match class.trim_start_matches("DB") {
            "PrimaryKey" => FieldClass::PrimaryKey,
            "ForeignKey" => FieldClass::ForeignKey,
            "Int" => FieldClass::Int,
            "BigInt" => FieldClass::BigInt,
            "Year" => FieldClass::Year,
            "Boolean" => FieldClass::Boolean,
            "Decimal" => FieldClass::Decimal,
            "Currency" => FieldClass::Currency,
            "Percentage" => FieldClass::Percentage,
            "Float" => FieldClass::Float,
            "Double" => FieldClass::Double,
            "Varchar" | "ClassNameVarchar" => FieldClass::Varchar(size),
            "Email" => FieldClass::Email,
            "Url" => FieldClass::Url,
            "Ip" => FieldClass::Ip,
            "Locale" => FieldClass::Locale,
            "MultiEnum" => FieldClass::MultiEnum(enum_values(args)),
            "Text" => FieldClass::Text,
            "HTMLText" | "HTMLFragment" => FieldClass::HTMLText,
            "HTMLVarchar" => FieldClass::HTMLVarchar(size),
            "Enum" => FieldClass::Enum(enum_values(args)),
            "ClassName" => FieldClass::ClassName,
            "Datetime" => FieldClass::Datetime,
            "Date" => FieldClass::Date,
            "Time" => FieldClass::Time,
            other => FieldClass::Other(other.to_string()),
        };
        let mut f = DBField { name: name.to_string(), class, value: PhpValue::Null, nullify_empty: true, args: args.to_string() };
        f.set_value(value);
        f
    }

    /// DBField::create_field() with the exception setValue() throws (invalid dates and times)
    pub fn try_create_field(spec: &str, value: PhpValue, name: &str) -> Result<DBField, String> {
        let mut f = Self::create_field(spec, PhpValue::Null, name);
        f.try_set_value(value)?;
        Ok(f)
    }

    /// setValue() with its exception; set_value() keeps an unparseable date as given (the ORM write path
    /// reports it through validate())
    pub fn try_set_value(&mut self, value: PhpValue) -> Result<(), String> {
        let kind = match self.class {
            FieldClass::Date => DateKind::Date,
            FieldClass::Datetime => DateKind::Datetime,
            FieldClass::Time => DateKind::Time,
            _ => {
                self.set_value(value);
                return Ok(());
            }
        };
        self.value = parse_date(&value, kind)?.map(PhpValue::Str).unwrap_or(PhpValue::Null);
        Ok(())
    }

    fn is_string(&self) -> bool {
        matches!(
            self.class,
            FieldClass::Varchar(_)
                | FieldClass::Text
                | FieldClass::HTMLText
                | FieldClass::HTMLVarchar(_)
                | FieldClass::Enum(_)
                | FieldClass::MultiEnum(_)
                | FieldClass::Email
                | FieldClass::Url
                | FieldClass::Ip
                | FieldClass::Locale
                | FieldClass::ClassName
        )
    }

    fn is_int(&self) -> bool {
        matches!(self.class, FieldClass::PrimaryKey | FieldClass::ForeignKey | FieldClass::Int | FieldClass::BigInt)
    }

    fn is_decimal(&self) -> bool {
        matches!(self.class, FieldClass::Decimal | FieldClass::Currency | FieldClass::Percentage)
    }

    /// setValue() – the casts of DBInt/DBForeignKey/DBBoolean/DBDecimal/DBFloat/DBDate
    pub fn set_value(&mut self, value: PhpValue) {
        self.value = match self.class {
            FieldClass::Datetime | FieldClass::Date | FieldClass::Time => {
                let kind = match self.class {
                    FieldClass::Date => DateKind::Date,
                    FieldClass::Datetime => DateKind::Datetime,
                    _ => DateKind::Time,
                };
                match parse_date(&value, kind) {
                    Ok(v) => v.map(PhpValue::Str).unwrap_or(PhpValue::Null),
                    Err(_) => value,
                }
            }
            FieldClass::Year => year_value(value),
            FieldClass::PrimaryKey | FieldClass::ForeignKey | FieldClass::Int | FieldClass::BigInt => {
                // DBForeignKey: blank string to 0
                let value = if self.class == FieldClass::ForeignKey && value == PhpValue::Str(String::new()) {
                    PhpValue::Int(0)
                } else {
                    value
                };
                // DBInt: cast string ints if they're valid (and fit a PHP int)
                match &value {
                    PhpValue::Str(s) if is_int_string(s) => s.parse::<i64>().map(PhpValue::Int).unwrap_or(value),
                    _ => value,
                }
            }
            FieldClass::Boolean => convert_boolean_like_value(value),
            FieldClass::Decimal | FieldClass::Currency | FieldClass::Percentage | FieldClass::Float | FieldClass::Double => {
                match &value {
                    PhpValue::Int(_) => PhpValue::Float(value.to_float()),
                    PhpValue::Str(_) if value.is_numeric() => PhpValue::Float(value.to_float()),
                    _ => value,
                }
            }
            _ => value,
        };
    }

    /// The field as an object of its class, for the classes ported to their own struct (the facade
    /// delegates to it)
    pub fn object(&self) -> Option<Box<dyn DBFieldTrait>> {
        let opts = || vec![("nullifyEmpty".to_string(), PhpValue::Bool(self.nullify_empty))];
        let size = || self.args.split(',').next().and_then(|a| a.trim().parse().ok()).unwrap_or(255);
        let mut o: Box<dyn DBFieldTrait> = match &self.class {
            FieldClass::Varchar(size) => Box::new(super::db_varchar::DBVarchar::new(Some(&self.name), *size as i64, opts())),
            FieldClass::Text => Box::new(super::db_text::DBText::new(Some(&self.name), opts())),
            FieldClass::Email => Box::new(super::db_email::DBEmail::new(Some(&self.name), size(), opts())),
            FieldClass::Url => Box::new(super::db_url::DBUrl::new(Some(&self.name), size(), opts())),
            FieldClass::Ip => Box::new(super::db_ip::DBIp::new(Some(&self.name), size(), opts())),
            FieldClass::HTMLText => Box::new(super::dbhtml_text::DBHTMLText::new(Some(&self.name), opts())),
            FieldClass::HTMLVarchar(size) => Box::new(super::dbhtml_varchar::DBHTMLVarchar::new(Some(&self.name), *size as i64, opts())),
            other => {
                let class = match other {
                    FieldClass::Int => "Int",
                    FieldClass::BigInt => "BigInt",
                    FieldClass::ForeignKey => "ForeignKey",
                    FieldClass::PrimaryKey => "PrimaryKey",
                    FieldClass::Year => "Year",
                    FieldClass::Boolean => "Boolean",
                    FieldClass::Decimal => "Decimal",
                    FieldClass::Currency => "Currency",
                    FieldClass::Percentage => "Percentage",
                    FieldClass::Float => "Float",
                    FieldClass::Double => "Double",
                    FieldClass::Enum(_) => "Enum",
                    FieldClass::MultiEnum(_) => "MultiEnum",
                    FieldClass::Date => "Date",
                    FieldClass::Datetime => "Datetime",
                    FieldClass::Time => "Time",
                    FieldClass::ClassName => "ClassName",
                    FieldClass::Locale => "Locale",
                    _ => return None,
                };
                let spec = if self.args.is_empty() { class.to_string() } else { format!("{class}({})", self.args) };
                create_object(&spec, Some(&self.name)).ok()?
            }
        };
        o.try_set_value(self.value.clone(), None, false).ok()?;
        Some(o)
    }

    /// exists()
    pub fn exists(&self) -> bool {
        if let Some(o) = self.object() {
            return o.exists();
        }
        if self.is_string() {
            // All truthy values and non-empty strings exist ('0' but not (int)0)
            return self.value.truthy() || matches!(&self.value, PhpValue::Str(s) if !s.is_empty());
        }
        self.value.truthy()
    }

    /// nullValue()
    pub fn null_value(&self) -> PhpValue {
        if let Some(o) = self.object() {
            return o.null_value();
        }
        if self.is_int() || matches!(self.class, FieldClass::Boolean) {
            PhpValue::Int(0)
        } else if self.is_decimal() || matches!(self.class, FieldClass::Float | FieldClass::Double) {
            PhpValue::Float(0.0)
        } else {
            PhpValue::Null
        }
    }

    /// prepValueForDB()
    pub fn prep_value_for_db(&self, value: &PhpValue) -> PhpValue {
        if let Some(o) = self.object() {
            return o.prep_value_for_db(value);
        }
        if self.is_string() {
            // DBString: isEmptyValue = !is_scalar || strlen === 0
            let empty = !value.is_scalar() || value.to_php_string().is_empty();
            if !empty {
                return PhpValue::Str(value.to_php_string());
            }
            if self.nullify_empty || value.is_null() {
                return PhpValue::Null;
            }
            return PhpValue::Str(String::new());
        }
        if self.is_int() {
            if *value == PhpValue::Bool(true) {
                return PhpValue::Int(1);
            }
            if value.is_empty() || !value.is_numeric() {
                return PhpValue::Int(0);
            }
            return PhpValue::Int(value.to_int());
        }
        match self.class {
            FieldClass::Boolean => PhpValue::Int(convert_boolean_like_value(value.clone()).truthy() as i64),
            FieldClass::Decimal | FieldClass::Currency | FieldClass::Percentage => {
                if *value == PhpValue::Bool(true) {
                    return PhpValue::Float(1.0);
                }
                if value.is_empty() || !value.is_numeric() {
                    return PhpValue::Float(0.0);
                }
                let f = value.to_float();
                if (f - value.to_int() as f64).abs() < f64::EPSILON {
                    PhpValue::Int(value.to_int())
                } else {
                    PhpValue::Float(f)
                }
            }
            // DBFloat::prepValueForDB(): the value itself
            FieldClass::Float | FieldClass::Double => {
                if *value == PhpValue::Bool(true) {
                    return PhpValue::Int(1);
                }
                if value.is_empty() || !value.is_numeric() {
                    return PhpValue::Int(0);
                }
                value.clone()
            }
            _ => {
                // DBField::prepValueForDB
                if value.is_null() || *value == PhpValue::Str(String::new()) || *value == PhpValue::Bool(false) || !value.is_scalar() {
                    PhpValue::Null
                } else {
                    value.clone()
                }
            }
        }
    }

    /// writeToManipulation(): the value this field writes into `$manipulation['fields']`
    pub fn write_to_manipulation(&self, fields: &mut Vec<(String, PhpValue)>) {
        if let Some(o) = self.object() {
            return o.write_to_manipulation(fields);
        }
        let v = if self.is_string() && !self.nullify_empty && self.value == PhpValue::Str(String::new()) {
            PhpValue::Str(String::new())
        } else if self.exists() {
            self.prep_value_for_db(&self.value)
        } else {
            self.null_value()
        };
        set_field(fields, &self.name, v);
    }

    /// DBField::validate() – the field_validators of the class (FieldValidator::validate skips null);
    /// a validator's exception (bccomp() of a malformed DBBigInt string) is a panic, like the PHP error
    pub fn validate(&self) -> ValidationResult {
        self.try_validate().unwrap_or_else(|e| panic!("{e}"))
    }
}

/// `preg_match('/^-?\d+$/')` and fits a PHP int
fn is_int_string(s: &str) -> bool {
    let d = s.strip_prefix('-').unwrap_or(s);
    !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().is_ok()
}

/// DBYear::setValue(): '0000' is 0, '00' 2000, digit strings are ints, 1-69 → 20xx and 70-99 → 19xx
fn year_value(value: PhpValue) -> PhpValue {
    let value = match &value {
        PhpValue::Str(s) if s == "0000" => PhpValue::Int(0),
        PhpValue::Str(s) if s == "00" => PhpValue::Int(2000),
        PhpValue::Str(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => s.parse::<i64>().map(PhpValue::Int).unwrap_or(value),
        _ => value,
    };
    match value {
        PhpValue::Int(i @ 1..=69) => PhpValue::Int(2000 + i),
        PhpValue::Int(i @ 70..=99) => PhpValue::Int(1900 + i),
        v => v,
    }
}

/// DBBoolean::convertBooleanLikeValue()
fn convert_boolean_like_value(value: PhpValue) -> PhpValue {
    if let PhpValue::Str(s) = &value {
        match s.to_lowercase().as_str() {
            "false" | "f" | "0" | "" => return PhpValue::Bool(false),
            "true" | "t" | "1" => return PhpValue::Bool(true),
            _ => {}
        }
    }
    match value {
        PhpValue::Int(0) => PhpValue::Bool(false),
        PhpValue::Int(1) => PhpValue::Bool(true),
        v => v,
    }
}

/// `$manipulation['fields'][$name] = $value` keeping insertion order
pub fn set_field(fields: &mut Vec<(String, PhpValue)>, name: &str, value: PhpValue) {
    match fields.iter_mut().find(|(k, _)| k == name) {
        Some(f) => f.1 = value,
        None => fields.push((name.to_string(), value)),
    }
}

// ---------------------------------------------------------------------------------------------
// `SilverStripe\ORM\FieldType\DBField` as a class hierarchy: one struct per PHP class (in its own
// file), DBField's methods on [`DBFieldTrait`] (defaults are DBField's implementations, kept as free
// functions in [`parent`] so an override can call `parent::…`). The enum [`DBField`] above stays the
// facade the ORM uses and delegates to these structs class by class.

use crate::core::config::config::Config;
use crate::core::validation::field_validation::field_validation_trait::{self as fvt, ValidatorArg};
use crate::forms::form_field::FieldRc;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, IndexSpec};
use crate::orm::data_object::DataObject;
use crate::orm::filters::search_filter::SearchFilter;
use crate::orm::queries::sql_select::SQLSelect;
use crate::php_serialize::Key;
use crate::view::i18n::Translator;
use crate::view::Engine;
use ::config::collections::config_collection_interface::Exclude;
use ::config::value::ConfigValue;

pub use super::db_indexable::DBIndexable;

/// DBField::class
pub const DB_FIELD: &str = "SilverStripe\\ORM\\FieldType\\DBField";

/// The record setValue() gets: the row array or the model the field belongs to
#[derive(Clone, Copy)]
pub enum Record<'a> {
    /// The row array (`$record` as an array).
    Array(&'a [(Key, PhpValue)]),
    /// The DataObject the field belongs to.
    Model(&'a DataObject),
}

/// DBField's properties
#[derive(Clone, Debug)]
pub struct DBFieldBase {
    /// protected mixed $value
    pub value: PhpValue,
    /// protected ?string $tableName
    pub table_name: Option<String>,
    /// protected ?string $name
    pub name: Option<String>,
    /// protected $arrayValue
    pub array_value: PhpValue,
    /// protected array $options
    pub options: Vec<(String, PhpValue)>,
    /// private mixed $defaultValue
    pub default_value: PhpValue,
}

impl DBFieldBase {
    /// The DBField properties `DBField::__construct($name)` sets: the name, every other property empty.
    pub fn new(name: Option<&str>) -> DBFieldBase {
        DBFieldBase {
            value: PhpValue::Null,
            table_name: None,
            name: name.map(String::from),
            array_value: PhpValue::Null,
            options: vec![],
            default_value: PhpValue::Null,
        }
    }

    /// `$this->options[$key]`
    pub fn option(&self, key: &str) -> Option<&PhpValue> {
        self.options.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// `$this->options[$key] = $value`
    pub fn set_option(&mut self, key: &str, value: PhpValue) {
        set_field(&mut self.options, key, value);
    }
}

/// the options array of a constructor argument (`['nullifyEmpty' => false]`)
pub fn options_of(v: &PhpValue) -> Vec<(String, PhpValue)> {
    match v {
        PhpValue::Array(a) => a.iter().map(|(k, v)| (k.to_value().to_php_string(), v.clone())).collect(),
        _ => vec![],
    }
}

/// DBField's methods; an implementor overrides what its PHP class overrides
pub trait DBFieldTrait {
    /// The DBField properties of the implementor.
    fn base(&self) -> &DBFieldBase;
    /// The DBField properties of the implementor, mutable.
    fn base_mut(&mut self) -> &mut DBFieldBase;

    /// static::class
    fn class(&self) -> &'static str;

    /// `$field instanceof $class` for the DBField classes
    fn is_a(&self, class: &str) -> bool {
        class == DB_FIELD || class == self.class()
    }

    /// __construct(): setOptions() then the default value set without marking it changed
    fn init(&mut self, options: Vec<(String, PhpValue)>) {
        if !options.is_empty() {
            self.set_options(options);
        }
        let value = self.get_default_value();
        self.set_value(value, None, false);
    }

    /// setName(); a different name once one is set raises a warning (Err)
    fn set_name(&mut self, name: &str) -> Result<(), String> {
        parent::set_name(self.base_mut(), name)
    }

    /// getName()
    fn get_name(&self) -> String {
        self.base().name.clone().unwrap_or_default()
    }

    /// getValue()
    fn get_value(&self) -> PhpValue {
        self.base().value.clone()
    }

    /// setValue($value, $record, $markChanged); Err is the exception a subclass throws for a bad value
    fn set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) {
        self.base_mut().value = value;
    }

    /// setValue() with the exception it throws
    fn try_set_value(&mut self, value: PhpValue, record: Option<Record>, mark_changed: bool) -> Result<(), String> {
        self.set_value(value, record, mark_changed);
        Ok(())
    }

    /// getDefaultValue()
    fn get_default_value(&self) -> PhpValue {
        self.base().default_value.clone()
    }

    /// setDefaultValue()
    fn set_default_value(&mut self, default_value: PhpValue) {
        self.base_mut().default_value = default_value;
    }

    /// setOptions()
    fn set_options(&mut self, options: Vec<(String, PhpValue)>) {
        self.base_mut().options = options;
    }

    /// getOptions()
    fn get_options(&self) -> Vec<(String, PhpValue)> {
        self.base().options.clone()
    }

    /// exists()
    fn exists(&self) -> bool {
        self.base().value.truthy()
    }

    /// prepValueForDB()
    fn prep_value_for_db(&self, value: &PhpValue) -> PhpValue {
        parent::prep_value_for_db(self, value)
    }

    /// writeToManipulation(): `$manipulation['fields']`
    fn write_to_manipulation(&self, fields: &mut Vec<(String, PhpValue)>) {
        parent::write_to_manipulation(self, fields)
    }

    /// addToQuery()
    fn add_to_query(&self, _query: &mut SQLSelect) {}

    /// setTable()
    fn set_table(&mut self, table_name: &str) {
        self.base_mut().table_name = Some(table_name.to_string());
    }

    /// getTable()
    fn get_table(&self) -> Option<String> {
        self.base().table_name.clone()
    }

    /// forTemplate()
    fn for_template(&self) -> String {
        self.xml()
    }

    /// HTMLATT()
    fn htmlatt(&self) -> String {
        crate::core::convert::raw2htmlatt(&raw_string(self.raw(), "DBField::HTMLATT()"))
    }

    /// URLATT()
    fn urlatt(&self) -> String {
        crate::view::dbfield::urlencode(&arg_string(self.raw(), "urlencode()"), false)
    }

    /// RAWURLATT()
    fn rawurlatt(&self) -> String {
        crate::view::dbfield::urlencode(&arg_string(self.raw(), "rawurlencode()"), true)
    }

    /// ATT()
    fn att(&self) -> String {
        crate::core::convert::raw2att(&raw_string(self.raw(), "DBField::ATT()"))
    }

    /// RAW()
    fn raw(&self) -> PhpValue {
        self.get_value()
    }

    /// JS()
    fn js(&self) -> String {
        crate::core::convert::raw2js(&raw_string(self.raw(), "DBField::JS()"))
    }

    /// JSON()
    fn json(&self) -> String {
        match self.raw() {
            PhpValue::Float(f) => crate::view::field_type::php_float_to_json(f),
            v => v.json_encode(),
        }
    }

    /// HTML()
    fn html(&self) -> String {
        self.xml()
    }

    /// XML()
    fn xml(&self) -> String {
        crate::core::convert::raw2xml(&raw_string(self.raw(), "DBField::XML()"))
    }

    /// CDATA()
    fn cdata(&self) -> String {
        self.xml()
    }

    /// nullValue()
    fn null_value(&self) -> PhpValue {
        PhpValue::Null
    }

    /// saveInto(): `$model->__set($name, $value)` (BadMethodCallException for a nameless field)
    fn save_into(&self, model: &mut DataObject) -> Result<(), String> {
        parent::save_into(self, model)
    }

    /// scaffoldFormField($title, $params)
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(crate::forms::form_field::rc(crate::forms::text_field::TextField::new(&self.get_name(), title, PhpValue::str(""), None)))
    }

    /// scaffoldSearchField($title)
    fn scaffold_search_field(&self, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
        self.scaffold_form_field(title, e)
    }

    /// defaultSearchFilter($name): an instance of the `default_search_filter_class` config
    fn default_search_filter(&self, name: Option<&str>) -> Option<Box<dyn SearchFilter>> {
        let name = name.filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| self.get_name());
        let class = Config::for_class(self.class()).get_string("default_search_filter_class").unwrap_or_default();
        crate::orm::filters::search_filter::create(&class, &name)
    }

    /// requireField() (abstract in DBField)
    fn require_field(&self, sm: &mut dyn DBSchemaManager);

    /// getFieldSpec() of the classes that have one (DBGenerated asks its child field); None: no such method
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        None
    }

    /// debug()
    fn debug(&self) -> String {
        let b = self.base();
        format!(
            "<ul>\n\t<li><b>Name:</b>{}</li>\n\t<li><b>Table:</b>{}</li>\n\t<li><b>Value:</b>{}</li>\n</ul>",
            b.name.clone().unwrap_or_default(),
            b.table_name.clone().unwrap_or_default(),
            b.value.to_php_string()
        )
    }

    /// __toString()
    fn to_string(&self) -> String {
        self.for_template()
    }

    /// getArrayValue() (deprecated)
    fn get_array_value(&self) -> PhpValue {
        self.base().array_value.clone()
    }

    /// setArrayValue() (deprecated)
    fn set_array_value(&mut self, value: PhpValue) {
        self.base_mut().array_value = value;
    }

    /// getSchemaValue()
    fn get_schema_value(&self) -> PhpValue {
        self.raw()
    }

    /// scalarValueOnly()
    fn scalar_value_only(&self) -> bool {
        true
    }

    /// getMinValue() (static)
    fn get_min_value(&self) -> PhpValue {
        PhpValue::Null
    }

    /// getMaxValue() (static)
    fn get_max_value(&self) -> PhpValue {
        PhpValue::Null
    }

    /// the Injector setting a service property (`properties` of the service spec) through its setter
    fn set_injected_property(&mut self, _property: &str, _value: PhpValue) {}

    /// FieldValidationTrait::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        self.get_value()
    }

    /// `call_user_func([$this, $argCall])` for the arg calls of `field_validators` (lower case method
    /// name); None: the method does not exist
    fn validator_arg(&self, method: &str) -> Option<PhpValue> {
        parent::validator_arg(self, method)
    }

    /// the field whose getIndexType() / getIndexSpecs() this one returns (DBGenerated: its child)
    fn index_field(&self) -> Option<&dyn DBFieldTrait> {
        None
    }

    /// the columns of getIndexSpecs() (DBComposite: one for each composite field)
    fn index_columns(&self) -> Vec<String> {
        vec![self.get_name()]
    }

    /// The fields CompositeFieldValidator validates (DBComposite: its composite fields)
    fn validation_children(&self) -> Vec<Box<dyn DBFieldTrait>> {
        vec![]
    }

    /// `$field->$method(...$args)` for the public methods of the class (case-insensitive, `method` in
    /// lower case); None: no such method
    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        parent::call(self, method, args)
    }

    /// `$field->$method(...$args)` for the public setters of the class (`method` in lower case): the
    /// return value (`$this` is `Object(class, "")`); None: no such setter; Err: a TypeError
    fn call_mut(&mut self, _method: &str, _args: &[PhpValue]) -> Option<Result<PhpValue, String>> {
        None
    }

    /// FieldValidationTrait::validate(); Err is the error a validator throws (bccomp() of a malformed
    /// DBBigInt string, a misconfigured `field_validators`)
    fn validate_with(&self, t: &Translator) -> Result<ValidationResult, String> {
        parent::validate(self, t)
    }
}

impl<T: DBFieldTrait + ?Sized> DBIndexable for T {
    /// setIndexType()
    fn set_index_type(&mut self, type_: PhpValue) -> Result<String, String> {
        let ok = matches!(&type_, PhpValue::Bool(_))
            || matches!(&type_, PhpValue::Str(s) if [super::db_indexable::TYPE_INDEX, super::db_indexable::TYPE_UNIQUE, super::db_indexable::TYPE_FULLTEXT].contains(&s.as_str()));
        if !ok {
            return Err(format!("InvalidArgumentException: {} is not a valid index type or boolean. Please see DBIndexable.", type_.to_php_string()));
        }
        self.base_mut().set_option("index", type_);
        Ok(self.to_string())
    }

    /// getIndexType()
    fn get_index_type(&self) -> Option<String> {
        if let Some(f) = self.index_field() {
            return f.get_index_type();
        }
        let type_ = match self.base().option("index") {
            Some(t) => t.clone(),
            None => match Config::for_class(self.class()).get("index", Exclude::NONE) {
                Some(ConfigValue::Bool(b)) => PhpValue::Bool(b),
                Some(ConfigValue::Str(s)) => PhpValue::Str(s),
                Some(ConfigValue::Int(i)) => PhpValue::Int(i),
                _ => PhpValue::Null,
            },
        };
        match type_ {
            PhpValue::Bool(false) => None,
            PhpValue::Bool(true) => Some(super::db_indexable::TYPE_DEFAULT.to_string()),
            // a null type is no index (falsy)
            PhpValue::Null => None,
            t => Some(t.to_php_string()).filter(|s| !s.is_empty() && s != "0"),
        }
    }

    /// getIndexSpecs()
    fn get_index_specs(&self) -> Option<IndexSpec> {
        if let Some(f) = self.index_field() {
            return f.get_index_specs();
        }
        self.get_index_type().map(|ty| IndexSpec { ty, columns: self.index_columns() })
    }
}

/// DBField's own implementations of the methods subclasses override (`parent::…`)
pub mod parent {
    use super::*;

    /// setName()
    pub fn set_name(base: &mut DBFieldBase, name: &str) -> Result<(), String> {
        if base.name.as_deref().is_some_and(|n| !n.is_empty() && n != name) {
            base.name = Some(name.to_string());
            return Err("DBField::setName() shouldn't be called once a DBField already has a name.It's partially immutable - it shouldn't be altered after it's given a value.".into());
        }
        base.name = Some(name.to_string());
        Ok(())
    }

    /// DBField::prepValueForDB()
    pub fn prep_value_for_db<T: DBFieldTrait + ?Sized>(this: &T, value: &PhpValue) -> PhpValue {
        if value.is_null() || *value == PhpValue::Str(String::new()) || *value == PhpValue::Bool(false) || (this.scalar_value_only() && !value.is_scalar()) {
            PhpValue::Null
        } else {
            value.clone()
        }
    }

    /// DBField::writeToManipulation()
    pub fn write_to_manipulation<T: DBFieldTrait + ?Sized>(this: &T, fields: &mut Vec<(String, PhpValue)>) {
        let v = if this.exists() { this.prep_value_for_db(&this.base().value) } else { this.null_value() };
        set_field(fields, &this.base().name.clone().unwrap_or_default(), v);
    }

    /// DBField::saveInto()
    pub fn save_into<T: DBFieldTrait + ?Sized>(this: &T, model: &mut DataObject) -> Result<(), String> {
        let name = this.base().name.clone().unwrap_or_default();
        if name.is_empty() || name == "0" {
            return Err(format!("BadMethodCallException: DBField::saveInto() Called on a nameless '{}' object", this.class()));
        }
        model.set_field(&name, this.base().value.clone());
        Ok(())
    }

    /// DBField's public methods by name
    pub fn call<T: DBFieldTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        let s = PhpValue::Str;
        let arg = |i: usize| args.get(i).cloned().unwrap_or(PhpValue::Null);
        Some(match method {
            "getname" => s(this.get_name()),
            "getvalue" => this.get_value(),
            "getdefaultvalue" => this.get_default_value(),
            "getoptions" => PhpValue::Array(this.get_options().into_iter().map(|(k, v)| (Key::from_str(&k), v)).collect()),
            "getindextype" => this.get_index_type().map(PhpValue::Str).unwrap_or(PhpValue::Bool(false)),
            "getindexspecs" => match this.get_index_specs() {
                Some(spec) => PhpValue::Array(vec![
                    (Key::Str("type".into()), s(spec.ty)),
                    (Key::Str("columns".into()), PhpValue::list(spec.columns.into_iter().map(PhpValue::Str).collect())),
                ]),
                None => PhpValue::Null,
            },
            "exists" => PhpValue::Bool(this.exists()),
            "prepvaluefordb" => this.prep_value_for_db(&arg(0)),
            "gettable" => this.get_table().map(PhpValue::Str).unwrap_or(PhpValue::Null),
            "fortemplate" => s(this.for_template()),
            "htmlatt" => s(this.htmlatt()),
            "urlatt" => s(this.urlatt()),
            "rawurlatt" => s(this.rawurlatt()),
            "att" => s(this.att()),
            "raw" => this.raw(),
            "js" => s(this.js()),
            "json" => s(this.json()),
            "html" => s(this.html()),
            "xml" => s(this.xml()),
            "cdata" => s(this.cdata()),
            "nullvalue" => this.null_value(),
            "debug" => s(this.debug()),
            "__tostring" => s(this.to_string()),
            "getschemavalue" => this.get_schema_value(),
            "scalarvalueonly" => PhpValue::Bool(this.scalar_value_only()),
            "getminvalue" => this.get_min_value(),
            "getmaxvalue" => this.get_max_value(),
            "getvalueforvalidation" => this.get_value_for_validation(),
            _ => return None,
        })
    }

    /// the arg calls every DBField answers
    pub fn validator_arg<T: DBFieldTrait + ?Sized>(this: &T, method: &str) -> Option<PhpValue> {
        match method {
            "getname" => Some(PhpValue::Str(this.get_name())),
            "getvalue" => Some(this.get_value()),
            "getdefaultvalue" => Some(this.get_default_value()),
            "gettable" => Some(this.get_table().map(PhpValue::Str).unwrap_or(PhpValue::Null)),
            "getminvalue" => Some(this.get_min_value()),
            "getmaxvalue" => Some(this.get_max_value()),
            "exists" => Some(PhpValue::Bool(this.exists())),
            "nullvalue" => Some(this.null_value()),
            "getschemavalue" => Some(this.get_schema_value()),
            "getvalueforvalidation" => Some(this.get_value_for_validation()),
            _ => None,
        }
    }

    /// FieldValidationTrait::validate() over getFieldValidators()
    pub fn validate<T: DBFieldTrait + ?Sized>(this: &T, t: &Translator) -> Result<ValidationResult, String> {
        // For composite fields e.g. MyCompositeField[MySubField] we want to use the name of the composite field
        let name = regex::Regex::new(r"\[[^\]]+\]$").unwrap().replace(&this.get_name(), "").into_owned();
        let value = this.get_value_for_validation();
        let mut result = ValidationResult::new();
        for (class, arg_calls) in fvt::get_classes_from_config(this.class()) {
            let mut args = vec![];
            for call in &arg_calls {
                args.push(match call {
                    None => PhpValue::Null,
                    Some(m) => this.validator_arg(&m.to_lowercase()).ok_or_else(|| format!("RuntimeException: Method {m} does not exist on {}", this.class()))?,
                });
            }
            result.combine_and(&validate_one(this, &class, &name, value.clone(), args, t)?);
        }
        Ok(result)
    }

    /// `Injector::inst()->createWithArgs($class, [$name, $value, ...$args])->validate()`
    fn validate_one<T: DBFieldTrait + ?Sized>(this: &T, class: &str, name: &str, value: PhpValue, args: Vec<PhpValue>, t: &Translator) -> Result<ValidationResult, String> {
        use crate::core::validation::field_validation::field_validator::FieldValidator;
        use crate::core::validation::field_validation::numeric_field_validator::NumericFieldValidator;
        const NS: &str = "SilverStripe\\Core\\Validation\\FieldValidation\\";
        let int = |i: usize| args.get(i).filter(|v| !v.is_null()).map(|v| v.to_int());
        match class.strip_prefix(NS).unwrap_or(class) {
            "BigIntFieldValidator" => super::super::db_field_validation::big_int(name, &value, t),
            "NumericNonStringFieldValidator" => {
                Ok(super::super::db_field_validation::NumericNonString(NumericFieldValidator::new(name, value, int(0), int(1))).validate(t))
            }
            "CompositeFieldValidator" => {
                // the value is the composite's fields, never null
                let mut result = ValidationResult::new();
                for child in this.validation_children() {
                    result.combine_and(&child.validate_with(t)?);
                }
                Ok(result)
            }
            _ => {
                let args = args.into_iter().map(ValidatorArg::Value).collect();
                let v = fvt::create_validator(class, name, value, args).ok_or_else(|| format!("FieldValidator {class} is not ported"))?;
                Ok(v.validate(t))
            }
        }
    }
}

/// `(string)` of a RAW() value a string method returns through Convert (an array comes back as an array:
/// the TypeError of the method's string return type, a panic like an uncaught PHP error)
pub fn raw_string(v: PhpValue, method: &str) -> String {
    if matches!(v, PhpValue::Array(_)) {
        panic!("TypeError: SilverStripe\\ORM\\FieldType\\{method}: Return value must be of type string, array returned");
    }
    v.to_php_string()
}

/// a RAW() value passed to a string parameter of a PHP function (TypeError for an array)
pub fn arg_string(v: PhpValue, function: &str) -> String {
    if matches!(v, PhpValue::Array(_)) {
        panic!("TypeError: {function}: Argument #1 ($string) must be of type string, array given");
    }
    v.to_php_string()
}

/// the PHP value of a spec argument
pub fn spec_arg(v: &serde_json::Value) -> PhpValue {
    use serde_json::Value as J;
    match v {
        J::Null => PhpValue::Null,
        J::Bool(b) => PhpValue::Bool(*b),
        J::Number(n) => n.as_i64().map(PhpValue::Int).unwrap_or_else(|| PhpValue::Float(n.as_f64().unwrap_or(0.0))),
        J::String(s) => PhpValue::Str(s.clone()),
        J::Array(a) => PhpValue::list(a.iter().map(spec_arg).collect()),
        J::Object(o) => PhpValue::Array(o.iter().map(|(k, v)| (Key::from_str(k), spec_arg(v))).collect()),
    }
}

/// The DBField classes [`create_object`] knows
const CLASSES: &[&str] = &[
    super::db_int::DB_INT,
    super::db_big_int::DB_BIG_INT,
    super::db_foreign_key::DB_FOREIGN_KEY,
    super::db_primary_key::DB_PRIMARY_KEY,
    super::db_year::DB_YEAR,
    super::db_boolean::DB_BOOLEAN,
    super::db_decimal::DB_DECIMAL,
    super::db_currency::DB_CURRENCY,
    super::db_percentage::DB_PERCENTAGE,
    super::db_float::DB_FLOAT,
    super::db_double::DB_DOUBLE,
    super::db_varchar::DB_VARCHAR,
    super::db_text::DB_TEXT,
    super::db_email::DB_EMAIL,
    super::db_url::DB_URL,
    super::db_ip::DB_IP,
    super::dbhtml_text::DBHTML_TEXT,
    super::dbhtml_varchar::DBHTML_VARCHAR,
    super::db_enum::DB_ENUM,
    super::db_multi_enum::DB_MULTI_ENUM,
    super::db_date::DB_DATE,
    super::db_datetime::DB_DATETIME,
    super::db_time::DB_TIME,
    super::db_class_name::DB_CLASS_NAME,
    super::db_class_name_varchar::DB_CLASS_NAME_VARCHAR,
    super::db_money::DB_MONEY,
    super::db_polymorphic_foreign_key::DB_POLYMORPHIC_FOREIGN_KEY,
    super::db_polymorphic_relation_aware_foreign_key::DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY,
    super::db_generated::DB_GENERATED,
    super::db_locale::DB_LOCALE,
];

/// `Injector::inst()->createWithArgs($spec, [$name, ...])` for a DBField spec (`Varchar(50)`, `HTMLText`,
/// `DBVarchar`, a fully qualified class): the service's class and `properties` from the Injector config
pub fn create_object(spec: &str, name: Option<&str>) -> Result<Box<dyn DBFieldTrait>, String> {
    use crate::core::injector::injector::Injector;
    let (service, args) = crate::core::class_info::ClassInfo::parse_class_spec(spec);
    let service = service.trim_start_matches('\\').to_string();
    let spec = Injector::inst().get_service_spec(&service, true);
    let class = match spec.as_ref().and_then(|s| s.get_str("class")) {
        Some(ConfigValue::Str(c)) => c.trim_start_matches('\\').to_string(),
        _ => service.clone(),
    };
    let class = CLASSES
        .iter()
        .find(|full| **full == class || full.rsplit('\\').next() == Some(class.as_str()))
        .copied()
        .ok_or_else(|| format!("SilverStripe\\Core\\Injector\\InjectorNotFoundException: Class {class} does not exist"))?;
    let args: Vec<PhpValue> = args.iter().map(spec_arg).collect();
    let arg = |i: usize| args.get(i).cloned().unwrap_or(PhpValue::Null);
    let int = |i: usize, d: i64| args.get(i).map(|v| v.to_int()).unwrap_or(d);
    // `?int $x = 9`: a non-int (null) argument is the default
    let opt_int = |i: usize| args.get(i).and_then(|v| match v {
        PhpValue::Int(n) => Some(*n),
        PhpValue::Str(_) if v.is_numeric() => Some(v.to_int()),
        PhpValue::Null => None,
        _ => None,
    });
    let float = |i: usize| args.get(i).map(|v| v.to_float()).unwrap_or(0.0);
    use super::*;
    let mut f: Box<dyn DBFieldTrait> = match class {
        db_varchar::DB_VARCHAR => Box::new(db_varchar::DBVarchar::new(name, int(0, 255), options_of(&arg(1)))),
        db_text::DB_TEXT => Box::new(db_text::DBText::new(name, options_of(&arg(0)))),
        db_email::DB_EMAIL => Box::new(db_email::DBEmail::new(name, int(0, 255), options_of(&arg(1)))),
        db_url::DB_URL => Box::new(db_url::DBUrl::new(name, int(0, 255), options_of(&arg(1)))),
        db_ip::DB_IP => Box::new(db_ip::DBIp::new(name, int(0, 255), options_of(&arg(1)))),
        dbhtml_text::DBHTML_TEXT => Box::new(dbhtml_text::DBHTMLText::new(name, options_of(&arg(0)))),
        dbhtml_varchar::DBHTML_VARCHAR => Box::new(dbhtml_varchar::DBHTMLVarchar::new(name, int(0, 255), options_of(&arg(1)))),
        db_int::DB_INT => Box::new(db_int::DBInt::new(name, int(0, 0))),
        db_big_int::DB_BIG_INT => Box::new(db_big_int::DBBigInt::new(name, int(0, 0))),
        db_foreign_key::DB_FOREIGN_KEY => Box::new(db_foreign_key::DBForeignKey::new(name, None)),
        db_primary_key::DB_PRIMARY_KEY => Box::new(db_primary_key::DBPrimaryKey::new(name, None)),
        db_year::DB_YEAR => Box::new(db_year::DBYear::new(name, options_of(&arg(0)))),
        db_boolean::DB_BOOLEAN => Box::new(db_boolean::DBBoolean::new(name, args.first().cloned().unwrap_or(PhpValue::Bool(false)))),
        db_decimal::DB_DECIMAL => Box::new(db_decimal::DBDecimal::new(name, opt_int(0), opt_int(1), float(2))),
        db_currency::DB_CURRENCY => Box::new(db_currency::DBCurrency::new(name, opt_int(0), opt_int(1), float(2))),
        db_percentage::DB_PERCENTAGE => Box::new(db_percentage::DBPercentage::new(name, int(0, 4))),
        db_float::DB_FLOAT => Box::new(db_float::DBFloat::new(name, float(0))),
        db_double::DB_DOUBLE => Box::new(db_double::DBDouble::new(name, float(0))),
        db_enum::DB_ENUM => Box::new(db_enum::DBEnum::new(name, arg(0), args.get(1).cloned().unwrap_or(PhpValue::Int(0)), options_of(&arg(2)))?),
        db_multi_enum::DB_MULTI_ENUM => Box::new(db_multi_enum::DBMultiEnum::new(name, arg(0), arg(1))?),
        db_date::DB_DATE => Box::new(db_date::DBDate::new(name, options_of(&arg(0)))),
        db_datetime::DB_DATETIME => Box::new(db_datetime::DBDatetime::new(name, options_of(&arg(0)))),
        db_time::DB_TIME => Box::new(db_time::DBTime::new(name, options_of(&arg(0)))),
        db_class_name::DB_CLASS_NAME => {
            let base = args.first().filter(|v| !v.is_null()).map(|v| v.to_php_string());
            Box::new(db_class_name::DBClassName::new(name, base, options_of(&arg(1)))?)
        }
        db_class_name_varchar::DB_CLASS_NAME_VARCHAR => {
            let base = args.first().filter(|v| !v.is_null()).map(|v| v.to_php_string());
            Box::new(db_class_name_varchar::DBClassNameVarchar::new(name, base, options_of(&arg(1))))
        }
        db_money::DB_MONEY => Box::new(db_money::DBMoney::new(name, options_of(&arg(0)))),
        db_polymorphic_foreign_key::DB_POLYMORPHIC_FOREIGN_KEY => Box::new(db_polymorphic_foreign_key::DBPolymorphicForeignKey::new(name, options_of(&arg(0)))),
        db_polymorphic_relation_aware_foreign_key::DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY => {
            Box::new(db_polymorphic_relation_aware_foreign_key::DBPolymorphicRelationAwareForeignKey::new(name, options_of(&arg(0))))
        }
        db_generated::DB_GENERATED => {
            let s = |i: usize| args.get(i).filter(|v| !v.is_null()).map(|v| v.to_php_string());
            Box::new(db_generated::DBGenerated::new(name, &s(0).unwrap_or_default(), &s(1).unwrap_or_default(), &s(2).unwrap_or_else(|| "VIRTUAL".into()))?)
        }
        db_locale::DB_LOCALE => Box::new(db_locale::DBLocale::new(name, int(0, 16))),
        _ => unreachable!(),
    };
    // the service's properties (set through their setters)
    if let Some(ConfigValue::Array(props)) = spec.as_ref().and_then(|s| s.get_str("properties")) {
        for (k, v) in props.iter() {
            let k = match k {
                ::config::value::Key::Int(i) => i.to_string(),
                ::config::value::Key::Str(s) => s.clone(),
            };
            f.set_injected_property(&k, PhpValue::json_decode(&v.to_json()).unwrap_or(PhpValue::Null));
        }
    }
    Ok(f)
}

/// DBField::create_field($spec, $value, $name) on the class hierarchy
pub fn create_field_object(spec: &str, value: PhpValue, name: Option<&str>) -> Result<Box<dyn DBFieldTrait>, String> {
    let mut f = create_object(spec, name)?;
    f.try_set_value(value, None, false)?;
    Ok(f)
}

/// a value passed to a `float` parameter of a PHP function (`number_format()`, `round()` …): ints,
/// floats, bools and numeric strings (a leading-numeric string with its warning); anything else is the
/// TypeError, a panic like an uncaught PHP error
pub(crate) fn float_param(v: &PhpValue, function: &str) -> f64 {
    match v {
        PhpValue::Null => 0.0,
        PhpValue::Bool(b) => *b as i64 as f64,
        PhpValue::Int(i) => *i as f64,
        PhpValue::Float(f) => *f,
        PhpValue::Str(s) => {
            static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            let re = RE.get_or_init(|| regex::Regex::new(r"^[ \t\n\r\x0B\x0C]*[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?").unwrap());
            match re.find(s) {
                Some(m) => m.as_str().trim().parse().unwrap_or(0.0),
                None => panic!("TypeError: {function}: Argument #1 ($num) must be of type float, string given"),
            }
        }
        PhpValue::Array(_) | PhpValue::Object(..) => panic!("TypeError: {function}: Argument #1 ($num) must be of type float, array given"),
    }
}

/// PHP's `filter_var($value, FILTER_VALIDATE_INT)` of a string: an optional sign and digits without
/// leading zeros, within the int range
pub(crate) fn filter_validate_int(s: &str) -> Option<i64> {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0b']);
    let d = t.strip_prefix(['-', '+']).unwrap_or(t);
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) || (d.len() > 1 && d.starts_with('0')) {
        return None;
    }
    t.parse().ok()
}
