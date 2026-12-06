//! The schema side of DBField and its subclasses: `Injector::create($spec, $name)` of a field spec,
//! `getFieldSpec()`, `getIndexType()` / `getIndexSpecs()`, `requireField()` and
//! DBComposite::compositeDatabaseFields(). One enum variant per PHP DBField subclass (like
//! `db_field.rs`), the methods dispatch like PHP's overrides.

use serde_json::Value;

use crate::core::class_info::ClassInfo;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, IndexSpec, Parts};
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::php_serialize::PhpValue;

/// The DBField subclass of a `SchemaField` with the constructor arguments its schema depends on.
#[derive(Clone, Debug)]
pub enum Kind {
    /// DBVarchar (and DBEmail, DBUrl, DBIp, DBLocale, DBHTMLVarchar, DBClassNameVarchar)
    Varchar {
        /// the column size (255 by default, 16 for DBLocale)
        size: i64,
    },
    /// DBText (and DBHTMLText / HTMLFragment)
    Text,
    /// DBInt
    Int {
        /// the default value
        default: i64,
    },
    /// DBBigInt
    BigInt {
        /// the default value
        default: i64,
    },
    /// DBForeignKey
    ForeignKey,
    /// DBPrimaryKey
    PrimaryKey {
        /// protected bool $autoIncrement
        auto_increment: bool,
    },
    /// DBYear
    Year,
    /// DBBoolean
    Boolean {
        /// the default value (0 or 1)
        default: i64,
    },
    /// DBDecimal (DBCurrency, DBPercentage)
    Decimal {
        /// the total number of digits (`$wholeSize`)
        whole: i64,
        /// the digits after the decimal point (`$decimalSize`)
        decimal: i64,
        /// the default value
        default: f64,
    },
    /// DBFloat
    Float {
        /// the default value
        default: f64,
    },
    /// DBDouble
    Double,
    /// DBEnum: values and default (index into the values or a value)
    Enum {
        /// the allowed values
        values: Vec<String>,
        /// the default value (none for no default)
        default: Option<String>,
    },
    /// DBMultiEnum: values and default
    MultiEnum {
        /// the allowed values
        values: Vec<String>,
        /// the default value (the spec's second argument)
        default: Option<String>,
    },
    /// DBClassName with its base class
    ClassName {
        /// the base class (the table's base data class when none)
        base: Option<String>,
    },
    /// DBDate
    Date,
    /// DBDatetime
    Datetime,
    /// DBTime
    Time,
    /// DBGenerated: the child field, expression and STORED / VIRTUAL
    Generated {
        /// the field the generated column is typed as
        child: Box<SchemaField>,
        /// the SQL expression
        expression: String,
        /// `STORED` or `VIRTUAL` (the default)
        generation_type: String,
    },
    /// DBComposite subclasses: `composite_db`
    Composite {
        /// the `composite_db` fields: (name suffix, spec)
        fields: Vec<(String, String)>,
        /// whether the composite fields get an index (DBPolymorphicForeignKey)
        index: bool,
    },
}

/// A DBField instance for the schema: `Injector::create($spec, $name)` of a db field spec.
#[derive(Clone, Debug)]
pub struct SchemaField {
    /// The class name parsed from the spec.
    pub class: String,
    /// The field name.
    pub name: String,
    /// The table the field belongs to (`$tableName`), when known.
    pub table: Option<String>,
    /// The DBField subclass and its arguments.
    pub kind: Kind,
    /// `$this->options` (only `index` and `default` matter here)
    pub options: serde_json::Map<String, Value>,
}

fn arg_str(a: Option<&Value>) -> Option<String> {
    match a {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn arg_i64(a: Option<&Value>, d: i64) -> i64 {
    match a {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(n.as_f64().unwrap_or(d as f64) as i64),
        Some(Value::Bool(b)) => *b as i64,
        Some(Value::String(s)) => s.parse().unwrap_or(d),
        _ => d,
    }
}

fn arg_f64(a: Option<&Value>, d: f64) -> f64 {
    match a {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(d),
        Some(Value::String(s)) => s.parse().unwrap_or(d),
        _ => d,
    }
}

fn arg_options(a: Option<&Value>) -> serde_json::Map<String, Value> {
    match a {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    }
}

/// DBEnum::setEnum(): a comma separated string or an array
fn enum_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => {
            let s = regex::Regex::new(r",\s*\n\s*$").unwrap().replace(s, "");
            regex::Regex::new(r"\s*,\s*").unwrap().split(s.trim_start()).map(|x| x.to_string()).collect()
        }
        Some(Value::Array(a)) => a.iter().filter_map(|x| arg_str(Some(x))).collect(),
        Some(Value::Object(m)) => m.values().filter_map(|x| arg_str(Some(x))).collect(),
        _ => vec![],
    }
}

/// DBEnum::__construct() default: a value of the list, or an index into it
fn enum_default(values: &[String], default: Option<&Value>, has_arg: bool) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    match default {
        // `$default && !is_int($default)`
        Some(Value::String(s)) if !s.is_empty() && s != "0" => values.iter().find(|v| *v == s).cloned(),
        Some(Value::Number(n)) => {
            let i = n.as_i64().unwrap_or(0);
            if i >= 0 && (i as usize) < values.len() {
                Some(values[i as usize].clone())
            } else {
                None
            }
        }
        None if !has_arg => Some(values[0].clone()),
        _ => None,
    }
}

impl SchemaField {
    /// Injector::create($spec, $name) for a db field spec (`Varchar(255)`, `Enum('A,B','A')` …)
    pub fn create(spec: &str, name: &str) -> SchemaField {
        let (class, args) = ClassInfo::parse_class_spec(spec);
        let short = class.rsplit('\\').next().unwrap_or(&class).to_string();
        let key = short.strip_prefix("DB").filter(|s| !s.is_empty() && s.chars().next().unwrap().is_uppercase()).unwrap_or(&short);
        let mut options = serde_json::Map::new();
        let kind = match key {
            "Varchar" | "Email" | "Url" | "Ip" | "HTMLVarchar" => {
                options = arg_options(args.get(1));
                // `$this->size = $size ? $size : 255`
                Kind::Varchar { size: match arg_i64(args.first(), 255) {
                    0 => 255,
                    s => s,
                } }
            }
            "Locale" => Kind::Varchar { size: arg_i64(args.first(), 16) },
            "ClassNameVarchar" => {
                options = arg_options(args.get(1));
                Kind::Varchar { size: 255 }
            }
            "Text" | "HTMLText" | "HTMLFragment" => {
                options = arg_options(args.first());
                Kind::Text
            }
            "Int" => Kind::Int { default: arg_i64(args.first(), 0) },
            "BigInt" => Kind::BigInt { default: arg_i64(args.first(), 0) },
            "ForeignKey" => Kind::ForeignKey,
            "PrimaryKey" => Kind::PrimaryKey { auto_increment: true },
            "Year" => Kind::Year,
            "Boolean" => Kind::Boolean { default: arg_i64(args.first(), 0) },
            "Decimal" | "Currency" => Kind::Decimal {
                whole: arg_i64(args.first(), 9),
                decimal: arg_i64(args.get(1), 2),
                default: arg_f64(args.get(2), 0.0),
            },
            "Percentage" => {
                let p = match arg_i64(args.first(), 4) {
                    0 => 4,
                    p => p,
                };
                Kind::Decimal { whole: p + 1, decimal: p, default: 0.0 }
            }
            "Float" => Kind::Float { default: arg_f64(args.first(), 0.0) },
            "Double" => Kind::Double,
            "Enum" => {
                options = arg_options(args.get(2));
                let values = enum_list(args.first());
                let default = enum_default(&values, args.get(1), args.len() > 1);
                // DBString: an empty default becomes null
                Kind::Enum { values, default }
            }
            "MultiEnum" => {
                let values = enum_list(args.first());
                Kind::MultiEnum { values, default: arg_str(args.get(1)) }
            }
            "ClassName" => {
                options = arg_options(args.get(1));
                Kind::ClassName { base: arg_str(args.first()) }
            }
            "Date" => Kind::Date,
            "Datetime" => Kind::Datetime,
            "Time" => Kind::Time,
            "Generated" => {
                let child = SchemaField::create(&arg_str(args.first()).unwrap_or_default(), name);
                Kind::Generated {
                    child: Box::new(child),
                    expression: arg_str(args.get(1)).unwrap_or_default(),
                    generation_type: arg_str(args.get(2)).unwrap_or_else(|| "VIRTUAL".into()),
                }
            }
            "PolymorphicForeignKey" => Kind::Composite {
                fields: vec![("ID".into(), "Int".into()), ("Class".into(), format!("DBClassName('{DATA_OBJECT}', ['index' => false])"))],
                index: true,
            },
            // silverstripe/assets DBFile
            "File" => Kind::Composite {
                fields: vec![
                    ("Hash".into(), "Varchar(255)".into()),
                    ("Filename".into(), "Varchar(255)".into()),
                    ("Variant".into(), "Varchar(255)".into()),
                ],
                index: false,
            },
            "Money" => Kind::Composite {
                fields: vec![("Currency".into(), "Varchar(3)".into()), ("Amount".into(), "Decimal(19,4)".into())],
                index: false,
            },
            other => panic!("Unknown DBField class {other} ({spec})"),
        };
        SchemaField { class, name: name.to_string(), table: None, kind, options }
    }

    /// DBField::getIndexType(): the `index` option, else the class's `index` config
    pub fn get_index_type(&self) -> Option<String> {
        if let Kind::Generated { child, .. } = &self.kind {
            return child.get_index_type();
        }
        let ty = match self.options.get("index") {
            Some(v) => v.clone(),
            None => Value::Bool(matches!(
                self.kind,
                Kind::ForeignKey | Kind::ClassName { .. } | Kind::Composite { index: true, .. }
            )),
        };
        match ty {
            Value::Bool(false) | Value::Null => None,
            Value::Bool(true) => Some("index".into()),
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// DBField::getIndexSpecs() / DBComposite::getIndexSpecs()
    pub fn get_index_specs(&self) -> Option<IndexSpec> {
        let ty = self.get_index_type()?;
        let columns = match &self.kind {
            Kind::Composite { fields, .. } => fields.iter().map(|(n, _)| format!("{}{n}", self.name)).collect(),
            _ => vec![self.name.clone()],
        };
        Some(IndexSpec { ty, columns })
    }

    /// DBComposite::compositeDatabaseFields()
    pub fn composite_database_fields(&self) -> Option<&[(String, String)]> {
        match &self.kind {
            Kind::Composite { fields, .. } => Some(fields),
            _ => None,
        }
    }

    /// `instanceof DBComposite`
    pub fn is_composite(&self) -> bool {
        matches!(self.kind, Kind::Composite { .. })
    }

    /// `instanceof DBGenerated`
    pub fn is_generated(&self) -> bool {
        matches!(self.kind, Kind::Generated { .. })
    }

    /// `instanceof DBText` (DBHTMLText included)
    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text)
    }

    /// DBString options: the `default` option (an empty one is null with nullifyEmpty)
    fn string_default(&self) -> Option<PhpValue> {
        match self.options.get("default") {
            Some(Value::String(s)) if !s.is_empty() => Some(PhpValue::Str(s.clone())),
            Some(Value::Number(n)) => Some(PhpValue::Str(n.to_string())),
            _ => None,
        }
    }

    /// DBClassNameTrait::getBaseClass()
    fn base_class(&self) -> String {
        if let Kind::ClassName { base: Some(b) } = &self.kind {
            return b.clone();
        }
        if let Some(t) = &self.table {
            if let Some(c) = DataObjectSchema::table_class(t) {
                return DataObjectSchema::base_data_class(&c);
            }
        }
        DATA_OBJECT.to_string()
    }

    /// DBClassNameTrait::getEnum(): subclassesFor(base) without DataObject
    fn class_name_enum(&self) -> Vec<String> {
        ClassInfo::subclasses_for(&self.base_class(), true).into_iter().filter(|c| c != DATA_OBJECT).collect()
    }

    /// DBEnum::getEnum()
    pub fn get_enum(&self) -> Vec<String> {
        match &self.kind {
            Kind::Enum { values, .. } | Kind::MultiEnum { values, .. } => values.clone(),
            Kind::ClassName { .. } => self.class_name_enum(),
            _ => vec![],
        }
    }

    /// DBField::getDefaultValue()
    pub fn get_default_value(&self) -> Option<PhpValue> {
        match &self.kind {
            Kind::Varchar { .. } | Kind::Text => self.string_default(),
            Kind::Int { default } | Kind::BigInt { default } => Some(PhpValue::Int(*default)),
            Kind::ForeignKey | Kind::PrimaryKey { .. } => Some(PhpValue::Int(0)),
            Kind::Boolean { default } => Some(PhpValue::Int((*default != 0) as i64)),
            Kind::Decimal { default, .. } | Kind::Float { default } => Some(PhpValue::Float(*default)),
            Kind::Enum { default, .. } | Kind::MultiEnum { default, .. } => default.clone().map(PhpValue::Str),
            Kind::ClassName { .. } => {
                // DBClassName::getDefaultValue(): `default_classname` of the base class, else the first option
                let base = self.base_class();
                if let Some(d) = DataObjectSchema::hooks(&base).and_then(|h| h.default_classname()) {
                    if ClassInfo::exists(d) {
                        return Some(PhpValue::Str(d.to_string()));
                    }
                }
                self.class_name_enum().into_iter().next().map(PhpValue::Str)
            }
            Kind::Generated { child, .. } => child.get_default_value(),
            _ => None,
        }
    }

    /// DBEnum::getEnumObsolete(): the values plus those still in the table
    fn get_enum_obsolete(&self, sm: &mut dyn DBSchemaManager) -> Vec<String> {
        let values = self.get_enum();
        let (Some(table), name) = (&self.table, &self.name) else { return values };
        if name.is_empty() {
            return values;
        }
        super::db_enum::enum_obsolete(table, name, values, sm)
    }

    /// DBField::getFieldSpec()
    pub fn get_field_spec(&self, sm: &mut dyn DBSchemaManager) -> FieldSpec {
        let arr = |ty: &str, parts: Parts| FieldSpec::Arr { ty: ty.into(), parts, generated: None };
        let default = self.get_default_value();
        match &self.kind {
            Kind::Varchar { size } => arr("varchar", Parts { datatype: "varchar".into(), precision: Some(size.to_string()), default, ..Default::default() }),
            Kind::Text => arr("text", Parts { datatype: "mediumtext".into(), default, ..Default::default() }),
            Kind::Int { .. } | Kind::ForeignKey => arr("int", Parts { datatype: "int".into(), precision: Some("11".into()), default, ..Default::default() }),
            Kind::BigInt { .. } => arr("bigint", Parts { datatype: "bigint".into(), precision: Some("8".into()), default, ..Default::default() }),
            Kind::PrimaryKey { auto_increment } => FieldSpec::Str(sm.id_column(false, *auto_increment)),
            Kind::Year => arr("year", Parts { datatype: "year".into(), precision: Some("4".into()), ..Default::default() }),
            Kind::Boolean { .. } => arr("boolean", Parts { datatype: "tinyint".into(), precision: Some("1".into()), default, ..Default::default() }),
            Kind::Decimal { whole, decimal, .. } => {
                arr("decimal", Parts { datatype: "decimal".into(), precision: Some(format!("{whole},{decimal}")), default, ..Default::default() })
            }
            Kind::Float { .. } => arr("float", Parts { datatype: "float".into(), default, ..Default::default() }),
            Kind::Double => FieldSpec::Str("double".into()),
            Kind::Enum { .. } | Kind::ClassName { .. } => {
                arr("enum", Parts { datatype: "enum".into(), enums: self.get_enum_obsolete(sm), default, ..Default::default() })
            }
            Kind::MultiEnum { values, .. } => arr("set", Parts { enums: values.clone(), default, ..Default::default() }),
            Kind::Date => arr("date", Parts { datatype: "date".into(), ..Default::default() }),
            Kind::Datetime => arr("datetime", Parts { datatype: "datetime".into(), ..Default::default() }),
            Kind::Time => arr("time", Parts { datatype: "time".into(), ..Default::default() }),
            Kind::Generated { child, .. } => child.get_field_spec(sm),
            Kind::Composite { .. } => FieldSpec::Str(String::new()),
        }
    }

    /// DBField::requireField() (DBComposite: each composite field, DBGenerated: generated column)
    pub fn require_field(&self, sm: &mut dyn DBSchemaManager) {
        let table = self.table.clone().unwrap_or_default();
        match &self.kind {
            Kind::Composite { fields, .. } => {
                for (f, spec) in fields {
                    let key = format!("{}{f}", self.name);
                    // DB::require_field($table, $key, $spec): a DBField spec string goes in as is
                    sm.require_field(&table, &key, &FieldSpec::Str(spec.clone()));
                }
            }
            Kind::Generated { child, expression, generation_type } => {
                let mut c = (**child).clone();
                c.table = self.table.clone();
                let spec = match c.get_field_spec(sm) {
                    FieldSpec::Str(s) => {
                        let d = Parts { default: c.get_default_value(), ..Default::default() };
                        FieldSpec::Str(sm.make_generated(&s, &d, expression, generation_type))
                    }
                    FieldSpec::Arr { ty, parts, .. } => {
                        FieldSpec::Arr { ty, parts, generated: Some((expression.clone(), generation_type.clone())) }
                    }
                };
                sm.require_field(&table, &self.name, &spec);
            }
            _ => {
                let spec = self.get_field_spec(sm);
                sm.require_field(&table, &self.name, &spec);
            }
        }
    }
}

/// DBSchemaManager::requireTable()'s loop body for one `$fieldSchema` entry
pub fn require_field_spec(sm: &mut dyn DBSchemaManager, table: &str, name: &str, spec: &str, has_auto_inc_pk: bool) {
    let spec = regex::Regex::new(r"(?i)^(enum\()\[(.*?)\]").unwrap().replace(spec, "${1}array(${2})").into_owned();
    let mut f = SchemaField::create(&spec, name);
    f.table = Some(table.to_string());
    if let Kind::PrimaryKey { auto_increment } = &mut f.kind {
        *auto_increment = has_auto_inc_pk;
    }
    f.require_field(sm);
}
