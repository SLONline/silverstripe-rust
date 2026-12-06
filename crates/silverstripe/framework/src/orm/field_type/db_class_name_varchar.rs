//! `SilverStripe\ORM\FieldType\DBClassNameVarchar` – a DBVarchar(255) holding a class name of the
//! subclasses of a base class (DBClassNameTrait), validated by the OptionFieldValidator.

use super::db_class_name_trait::{self, ClassNameProps, DBClassNameTrait};
use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use super::db_string::{self, DBStringTrait, DB_STRING};
use super::db_varchar::{self, db_varchar_forward, DBVarchar, DBVarcharTrait, DB_VARCHAR};
use crate::php_serialize::PhpValue;

/// DBClassNameVarchar::class
pub const DB_CLASS_NAME_VARCHAR: &str = "SilverStripe\\ORM\\FieldType\\DBClassNameVarchar";

/// `SilverStripe\ORM\FieldType\DBClassNameVarchar`: a class name stored as a varchar.
#[derive(Clone, Debug)]
pub struct DBClassNameVarchar {
    /// The DBVarchar properties (the PHP parent class).
    pub varchar: DBVarchar,
    /// The DBClassNameTrait properties.
    pub class_name: ClassNameProps,
}

impl DBClassNameVarchar {
    /// __construct($name = null, $baseClass = null, $options = []) (DBClassNameTrait's): a DBVarchar(255)
    pub fn new(name: Option<&str>, base_class: Option<String>, options: Vec<(String, PhpValue)>) -> DBClassNameVarchar {
        let mut f = DBClassNameVarchar { varchar: DBVarchar::alloc(name, 255), class_name: ClassNameProps::default() };
        f.set_base_class(base_class);
        f.init(db_string::construct_options(options));
        f
    }
}

impl DBFieldTrait for DBClassNameVarchar {
    fn base(&self) -> &DBFieldBase {
        &self.varchar.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.varchar.base
    }
    fn class(&self) -> &'static str {
        DB_CLASS_NAME_VARCHAR
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_CLASS_NAME_VARCHAR, DB_VARCHAR, DB_STRING, DB_FIELD].contains(&class)
    }
    db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_varchar_forward!(require_field, get_field_spec, scaffold_form_field);

    /// setValue() (DBClassNameTrait's)
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, _mark_changed: bool) {
        self.varchar.base.value = value;
        db_class_name_trait::keep_record(self, record);
    }

    /// the arg calls of `field_validators` (`getEnum`), then DBVarchar's
    fn validator_arg(&self, method: &str) -> Option<PhpValue> {
        match method {
            "getenum" => db_class_name_trait::call(self, "getenum"),
            _ => db_varchar::validator_arg(self, method),
        }
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        db_class_name_trait::call(self, method).or_else(|| db_varchar::call(self, method, args))
    }
}

impl DBStringTrait for DBClassNameVarchar {}

impl DBVarcharTrait for DBClassNameVarchar {
    fn varchar(&self) -> &DBVarchar {
        &self.varchar
    }
}

impl DBClassNameTrait for DBClassNameVarchar {
    fn class_name_props(&self) -> &ClassNameProps {
        &self.class_name
    }
    fn class_name_props_mut(&mut self) -> &mut ClassNameProps {
        &mut self.class_name
    }
}
