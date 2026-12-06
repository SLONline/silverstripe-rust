//! `SilverStripe\ORM\FieldType\DBMultiEnum` – a DBEnum holding several of its values, comma separated
//! (a `set` column), validated by the MultiOptionFieldValidator and scaffolded as a CheckboxSetField.

use super::db_enum::{self, db_enum_forward, DBEnum, DBEnumTrait, DB_ENUM};
use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use crate::forms::checkbox_set_field::CheckboxSetField;
use crate::forms::form_field::{rc, FieldRc};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBMultiEnum::class
pub const DB_MULTI_ENUM: &str = "SilverStripe\\ORM\\FieldType\\DBMultiEnum";

/// `SilverStripe\ORM\FieldType\DBMultiEnum`: several values of a fixed list.
#[derive(Clone, Debug)]
pub struct DBMultiEnum {
    /// The DBEnum properties (the PHP parent class).
    pub db_enum: DBEnum,
}

impl DBMultiEnum {
    /// __construct($name = null, $enum = null, $default = null); Err is the InvalidArgumentException of
    /// a default that is not in the list
    pub fn new(name: Option<&str>, enum_: PhpValue, default: PhpValue) -> Result<DBMultiEnum, String> {
        // MultiEnum needs to take care of its own defaults
        let mut f = DBMultiEnum { db_enum: DBEnum::alloc(name) };
        let options = f.db_enum.construct_enum(enum_, PhpValue::Null, vec![])?;
        f.init(db_string::construct_options(options));

        // Validate and assign the default
        f.db_enum.default = None;
        if default.truthy() {
            static SEP: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            let default = default.to_php_string();
            let trimmed = crate::view::dbfield::php_trim(&default);
            let defaults: Vec<&str> = SEP.get_or_init(|| regex::Regex::new(r" *, *").unwrap()).split(trimmed).collect();
            for this_default in &defaults {
                let d = PhpValue::str(*this_default);
                if !f.db_enum.enum_.iter().any(|v| d.loose_eq(v)) {
                    return Err(format!(
                        "InvalidArgumentException: Enum::__construct() The default value '{this_default}' does not match any item in the enumeration"
                    ));
                }
            }
            f.db_enum.default = Some(defaults.join(","));
        }
        Ok(f)
    }
}

impl DBFieldTrait for DBMultiEnum {
    fn base(&self) -> &DBFieldBase {
        &self.db_enum.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.db_enum.base
    }
    fn class(&self) -> &'static str {
        DB_MULTI_ENUM
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_MULTI_ENUM, DB_ENUM, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_enum_forward!(require_field, scaffold_search_field, validator_arg, call);

    /// getValueForValidation(): a string value as its list of values
    fn get_value_for_validation(&self) -> PhpValue {
        match self.get_value() {
            PhpValue::Str(s) => PhpValue::list(s.split(',').map(PhpValue::str).collect()),
            value => value,
        }
    }

    /// getFieldSpec(): DBEnum's as a `set` of the declared values, without a datatype
    fn get_field_spec(&self, sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        let FieldSpec::Arr { mut parts, generated, .. } = db_enum::get_field_spec(self, sm) else { unreachable!() };
        parts.enums = self.db_enum.enum_.iter().map(|v| v.to_php_string()).collect();
        parts.datatype = String::new();
        Some(FieldSpec::Arr { ty: "set".into(), parts, generated })
    }

    /// scaffoldFormField() (DBEnum's, with this formField())
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(self.form_field(title, None, false, PhpValue::str(""), None))
    }
}

impl DBStringTrait for DBMultiEnum {}

impl DBEnumTrait for DBMultiEnum {
    fn db_enum(&self) -> &DBEnum {
        &self.db_enum
    }
    fn db_enum_mut(&mut self) -> &mut DBEnum {
        &mut self.db_enum
    }

    /// formField(): a CheckboxSetField of the values
    fn form_field(&self, title: Option<PhpValue>, name: Option<&str>, has_empty: bool, value: PhpValue, _empty_string: Option<&str>) -> FieldRc {
        let title = title.filter(|t| t.truthy()).unwrap_or_else(|| PhpValue::Str(self.get_name()));
        let name = name.filter(|n| !n.is_empty() && *n != "0").map(String::from).unwrap_or_else(|| self.get_name());
        rc(CheckboxSetField::new(&name, Some(title), self.enum_values(has_empty), value))
    }
}
