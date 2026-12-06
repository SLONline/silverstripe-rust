//! `SilverStripe\ORM\FieldType\DBPrimaryKey` – the ID column of a table: a DBInt whose column spec is the
//! schema manager's IdColumn(), not scaffolded in forms, exact match search.

use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use super::db_int::{self, db_int_forward, DBInt, DBIntTrait, DB_INT};
use crate::forms::form_field::FieldRc;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::orm::data_object::DataObject;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBPrimaryKey::class
pub const DB_PRIMARY_KEY: &str = "SilverStripe\\ORM\\FieldType\\DBPrimaryKey";

/// `SilverStripe\ORM\FieldType\DBPrimaryKey`: the ID column of a table.
#[derive(Clone, Debug)]
pub struct DBPrimaryKey {
    /// The DBInt properties (the PHP parent class).
    pub int: DBInt,
    /// protected ?DataObject $object
    pub object: Option<DataObject>,
    /// protected bool $autoIncrement
    pub auto_increment: bool,
}

impl DBPrimaryKey {
    /// __construct($name, $object = null)
    pub fn new(name: Option<&str>, object: Option<DataObject>) -> DBPrimaryKey {
        let mut f = DBPrimaryKey { int: DBInt::alloc(name, 0), object, auto_increment: true };
        f.init(vec![]);
        f
    }

    /// setAutoIncrement()
    pub fn set_auto_increment(&mut self, auto_increment: bool) {
        self.auto_increment = auto_increment;
    }

    /// getAutoIncrement()
    pub fn get_auto_increment(&self) -> bool {
        self.auto_increment
    }
}

impl DBFieldTrait for DBPrimaryKey {
    fn base(&self) -> &DBFieldBase {
        &self.int.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.int.base
    }
    fn class(&self) -> &'static str {
        DB_PRIMARY_KEY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_PRIMARY_KEY, DB_INT, DB_FIELD].contains(&class)
    }
    db_int_forward!(require_field, null_value, prep_value_for_db, get_min_value, get_max_value);

    /// getFieldSpec(): the schema manager's IdColumn()
    fn get_field_spec(&self, sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(FieldSpec::Str(sm.id_column(false, self.get_auto_increment())))
    }

    /// scaffoldFormField(): none
    fn scaffold_form_field(&self, _title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        None
    }

    /// scaffoldSearchField(): DBInt's form field
    fn scaffold_search_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        db_int::scaffold_form_field(self, title)
    }

    /// setValue(): DBInt's, keeping the record it is set from
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, _mark_changed: bool) {
        db_int::set_value(self, value);
        if let Some(Record::Model(r)) = record {
            self.object = Some(r.clone());
        }
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        match method {
            "getautoincrement" => Some(PhpValue::Bool(self.auto_increment)),
            _ => db_int::call(self, method, args),
        }
    }

    fn call_mut(&mut self, method: &str, args: &[PhpValue]) -> Option<Result<PhpValue, String>> {
        match method {
            // setAutoIncrement(bool $autoIncrement): static
            "setautoincrement" => {
                self.set_auto_increment(args.first().is_some_and(|v| !v.is_empty()));
                Some(Ok(PhpValue::Object(DB_PRIMARY_KEY.into(), String::new())))
            }
            _ => None,
        }
    }
}

impl DBIntTrait for DBPrimaryKey {}
