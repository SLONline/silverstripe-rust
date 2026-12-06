//! `SilverStripe\ORM\FieldType\DBForeignKey` – the ID of a has_one relation: a DBInt with an index,
//! exact match search, a blank string set as 0, and the record it belongs to (for its scaffolded field).

use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use super::db_int::{self, db_int_forward, DBInt, DBIntTrait, DB_INT};
use crate::forms::form_field::FieldRc;
use crate::forms::form_scaffolder::{scaffold_has_one, HasOneArgs, ScaffoldContext};
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBForeignKey::class
pub const DB_FOREIGN_KEY: &str = "SilverStripe\\ORM\\FieldType\\DBForeignKey";

/// `SilverStripe\ORM\FieldType\DBForeignKey`: the ID column of a has_one relation.
#[derive(Clone, Debug)]
pub struct DBForeignKey {
    /// The DBInt properties (the PHP parent class).
    pub int: DBInt,
    /// protected ?DataObject $object
    pub object: Option<DataObject>,
}

impl DBForeignKey {
    /// __construct($name, $object = null)
    pub fn new(name: Option<&str>, object: Option<DataObject>) -> DBForeignKey {
        let mut f = DBForeignKey { int: DBInt::alloc(name, 0), object };
        f.init(vec![]);
        f
    }

    /// scaffoldFormField(): the has_one's scaffoldFormFieldForHasOne() field of the related class (none
    /// without the record or a has_one of the name less `ID`); the scaffolding needs the request's context
    pub fn scaffold_form_field_in(&self, title: Option<PhpValue>, ctx: &ScaffoldContext) -> Option<FieldRc> {
        let object = self.object.as_ref()?;
        let name = self.get_name();
        let relation_name = name.get(..name.len().saturating_sub(2)).unwrap_or("");
        let has_one_class = DataObjectSchema::has_one_component(object.class(), relation_name)?;
        scaffold_has_one(&HasOneArgs { class: &has_one_class, field_name: &name, title, relation_name, owner: object, ctx })
    }
}

impl DBFieldTrait for DBForeignKey {
    fn base(&self) -> &DBFieldBase {
        &self.int.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.int.base
    }
    fn class(&self) -> &'static str {
        DB_FOREIGN_KEY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_FOREIGN_KEY, DB_INT, DB_FIELD].contains(&class)
    }
    db_int_forward!(require_field, get_field_spec, null_value, prep_value_for_db, get_max_value, call);

    /// setValue(): the record it is set from, a blank string as 0
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, _mark_changed: bool) {
        if let Some(Record::Model(r)) = record {
            self.object = Some(r.clone());
        }
        // Convert blank string to 0, this is sometimes required when calling DataObject::setCastedValue()
        // after a form submission where the value is a blank string when no value is selected
        let value = if value == PhpValue::str("") { PhpValue::Int(0) } else { value };
        db_int::set_value(self, value)
    }

    /// scaffoldFormField(): without the request's context only the cases without a field
    /// ([`DBForeignKey::scaffold_form_field_in`] scaffolds the relation)
    fn scaffold_form_field(&self, _title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        None
    }

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::Int(0)
    }
}

impl DBIntTrait for DBForeignKey {}
