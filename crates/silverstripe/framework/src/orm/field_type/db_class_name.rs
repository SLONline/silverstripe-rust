//! `SilverStripe\ORM\FieldType\DBClassName` – a DBEnum of the subclasses of a base class
//! (DBClassNameTrait), the `ClassName` column of a DataObject table.

use super::db_class_name_trait::{self, ClassNameProps, DBClassNameTrait};
use super::db_enum::{self, db_enum_forward, DBEnum, DBEnumTrait, DB_ENUM};
use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::php_serialize::PhpValue;

/// DBClassName::class
pub const DB_CLASS_NAME: &str = "SilverStripe\\ORM\\FieldType\\DBClassName";

/// `SilverStripe\ORM\FieldType\DBClassName`: a class name stored as an enum.
#[derive(Clone, Debug)]
pub struct DBClassName {
    /// The DBEnum properties (the PHP parent class).
    pub db_enum: DBEnum,
    /// The DBClassNameTrait properties.
    pub class_name: ClassNameProps,
}

impl DBClassName {
    /// __construct($name = null, $baseClass = null, $options = []) (DBClassNameTrait's): DBEnum's
    /// constructor without values
    pub fn new(name: Option<&str>, base_class: Option<String>, options: Vec<(String, PhpValue)>) -> Result<DBClassName, String> {
        let mut f = DBClassName { db_enum: DBEnum::alloc(name), class_name: ClassNameProps::default() };
        f.set_base_class(base_class);
        let options = f.db_enum.construct_enum(PhpValue::Null, PhpValue::Null, options)?;
        f.init(db_string::construct_options(options));
        Ok(f)
    }
}

impl DBFieldTrait for DBClassName {
    fn base(&self) -> &DBFieldBase {
        &self.db_enum.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.db_enum.base
    }
    fn class(&self) -> &'static str {
        DB_CLASS_NAME
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_CLASS_NAME, DB_ENUM, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_enum_forward!(require_field, scaffold_form_field, scaffold_search_field, validator_arg);

    /// setValue() (DBClassNameTrait's)
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, _mark_changed: bool) {
        self.db_enum.base.value = value;
        db_class_name_trait::keep_record(self, record);
    }

    /// getDefaultValue(): the assigned default, else the default class name
    fn get_default_value(&self) -> PhpValue {
        // Check for assigned default
        let default = self.base().default_value.clone();
        if default.truthy() {
            return default;
        }
        self.get_default_class_name()
    }

    /// getFieldSpec(): DBEnum's with the utf8 charset (the schema manager's parts carry no charset)
    fn get_field_spec(&self, sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(db_enum::get_field_spec(self, sm))
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        db_class_name_trait::call(self, method).or_else(|| db_enum::call(self, method, args))
    }
}

impl DBStringTrait for DBClassName {}

impl DBEnumTrait for DBClassName {
    fn db_enum(&self) -> &DBEnum {
        &self.db_enum
    }
    fn db_enum_mut(&mut self) -> &mut DBEnum {
        &mut self.db_enum
    }

    /// getEnum() (DBClassNameTrait's)
    fn get_enum(&self) -> Vec<PhpValue> {
        self.class_name_enum().into_iter().map(PhpValue::Str).collect()
    }

    /// getDefault() (deprecated): the assigned default, else the default class name
    fn get_default(&self) -> PhpValue {
        let default = match &self.db_enum.default {
            Some(d) => PhpValue::Str(d.clone()),
            None => DBFieldTrait::get_default_value(self),
        };
        if default.truthy() {
            return default;
        }
        self.get_default_class_name()
    }
}

impl DBClassNameTrait for DBClassName {
    fn class_name_props(&self) -> &ClassNameProps {
        &self.class_name
    }
    fn class_name_props_mut(&mut self) -> &mut ClassNameProps {
        &mut self.class_name
    }
}
