//! `SilverStripe\ORM\FieldType\DBPolymorphicForeignKey` – a DBComposite of `ID` (Int) and `Class`
//! (DBClassName of DataObject): a has_one to any DataObject class. DBPolymorphicRelationAwareForeignKey
//! embeds it and takes its methods through [`DBPolymorphicForeignKeyTrait`].

use super::db_composite::{self, DBCompositeBase, DBCompositeTrait, DB_COMPOSITE};
use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::core::class_info::ClassInfo;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DATA_OBJECT;
use crate::orm::data_object::OrmError;
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};

/// DBPolymorphicForeignKey::class
pub const DB_POLYMORPHIC_FOREIGN_KEY: &str = "SilverStripe\\ORM\\FieldType\\DBPolymorphicForeignKey";

/// `SilverStripe\ORM\FieldType\DBPolymorphicForeignKey`: a has_one to any DataObject class (ID and class).
#[derive(Clone, Debug)]
pub struct DBPolymorphicForeignKey {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// The DBComposite properties.
    pub composite: DBCompositeBase,
}

impl DBPolymorphicForeignKey {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBPolymorphicForeignKey {
        let mut f = DBPolymorphicForeignKey::alloc(name);
        f.init(options);
        f
    }

    /// an instance before its constructor runs
    pub fn alloc(name: Option<&str>) -> DBPolymorphicForeignKey {
        DBPolymorphicForeignKey { base: DBFieldBase::new(name), composite: DBCompositeBase::default() }
    }
}

/// `is_subclass_of($class, DataObject::class)`
fn is_data_object_subclass(class: &str) -> bool {
    !class.eq_ignore_ascii_case(DATA_OBJECT) && ClassInfo::ancestry(class).iter().any(|(l, _)| l.eq_ignore_ascii_case(DATA_OBJECT))
}

/// get_debug_type() of a value
fn debug_type(v: &PhpValue) -> &'static str {
    match v {
        PhpValue::Null => "null",
        PhpValue::Bool(_) => "bool",
        PhpValue::Int(_) => "int",
        PhpValue::Float(_) => "float",
        PhpValue::Str(_) => "string",
        PhpValue::Array(_) => "array",
        PhpValue::Object(..) => "object",
    }
}

/// DBPolymorphicForeignKey's own methods
pub trait DBPolymorphicForeignKeyTrait: DBCompositeTrait {
    /// getClassValue()
    fn get_class_value(&self) -> Option<String> {
        Some(self.get_field("Class")).filter(|v| !v.is_null()).map(|v| v.to_php_string())
    }

    /// setClassValue($value, $markChanged = true)
    fn set_class_value(&mut self, value: &str, mark_changed: bool) {
        self.set_field("Class", PhpValue::str(value), mark_changed).expect("Class is a composite field");
    }

    /// getIDValue(): `?int` (a numeric string is cast; Err is the TypeError of anything else)
    fn get_id_value(&self) -> Result<Option<i64>, String> {
        match self.get_field("ID") {
            PhpValue::Null => Ok(None),
            PhpValue::Int(i) => Ok(Some(i)),
            PhpValue::Bool(b) => Ok(Some(b as i64)),
            PhpValue::Float(f) if f.fract() == 0.0 => Ok(Some(f as i64)),
            v @ PhpValue::Str(_) if v.is_numeric() && v.to_float().fract() == 0.0 => Ok(Some(v.to_int())),
            v => Err(format!(
                "TypeError: {}::getIDValue(): Return value must be of type ?int, {} returned",
                DB_POLYMORPHIC_FOREIGN_KEY,
                debug_type(&v)
            )),
        }
    }

    /// setIDValue($value, $markChanged = true)
    fn set_id_value(&mut self, value: i64, mark_changed: bool) {
        self.set_field("ID", PhpValue::Int(value), mark_changed).expect("ID is a composite field");
    }

    /// whether getValue() has a record to look up: an ID and a DataObject subclass
    fn has_record_value(&self) -> bool {
        let id = self.get_id_value().ok().flatten().unwrap_or(0);
        let class = self.get_class_value().unwrap_or_default();
        id != 0 && !class.is_empty() && class != "0" && is_data_object_subclass(&class)
    }

    /// getValue(): the record (`DataObject::get($class)->byID($id)`), None without one
    fn get_value_in(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        if !self.has_record_value() {
            return Ok(None);
        }
        let id = self.get_id_value().ok().flatten().unwrap_or(0);
        DataObject::get_by_id(ds, &self.get_class_value().unwrap_or_default(), id)
    }

    /// setValue() of a DataObject value: its ID and class
    fn set_value_record(&mut self, value: &DataObject, record: Option<Record>, mark_changed: bool) {
        let v = PhpValue::Array(vec![
            (Key::Str("ID".into()), value.get_field("ID")),
            (Key::Str("Class".into()), PhpValue::str(value.class())),
        ]);
        db_composite::set_value(self, &v, None, record, mark_changed);
    }
}

/// DBPolymorphicForeignKey's public methods by name (then DBComposite's)
pub fn call<T: DBPolymorphicForeignKeyTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    Some(match method {
        "getclassvalue" => this.get_class_value().map(PhpValue::Str).unwrap_or(PhpValue::Null),
        "getidvalue" => match this.get_id_value() {
            Ok(v) => v.map(PhpValue::Int).unwrap_or(PhpValue::Null),
            Err(e) => panic!("{e}"),
        },
        "setclassvalue" | "setidvalue" => return None,
        _ => return db_composite::call(this, method, args),
    })
}

/// DBPolymorphicForeignKey's setters by name: setClassValue(string), setIDValue(int) (coercive
/// typing: a numeric string is cast, anything else is a TypeError)
pub fn call_mut<T: DBPolymorphicForeignKeyTrait + ?Sized>(this: &mut T, method: &str, args: &[PhpValue]) -> Option<Result<PhpValue, String>> {
    let mark_changed = args.get(1).is_none_or(|v| !v.is_empty());
    let arg = args.first().cloned().unwrap_or(PhpValue::Null);
    Some(match method {
        "setclassvalue" => match &arg {
            PhpValue::Null | PhpValue::Array(_) | PhpValue::Object(..) => Err(format!(
                "TypeError: {DB_POLYMORPHIC_FOREIGN_KEY}::setClassValue(): Argument #1 ($value) must be of type string, {} given",
                debug_type(&arg)
            )),
            v => {
                this.set_class_value(&v.to_php_string(), mark_changed);
                Ok(PhpValue::Null)
            }
        },
        "setidvalue" => match &arg {
            PhpValue::Int(i) => {
                this.set_id_value(*i, mark_changed);
                Ok(PhpValue::Null)
            }
            PhpValue::Bool(b) => {
                this.set_id_value(*b as i64, mark_changed);
                Ok(PhpValue::Null)
            }
            PhpValue::Float(f) if f.fract() == 0.0 => {
                this.set_id_value(*f as i64, mark_changed);
                Ok(PhpValue::Null)
            }
            v @ PhpValue::Str(_) if v.is_numeric() && v.to_float().fract() == 0.0 => {
                this.set_id_value(v.to_int(), mark_changed);
                Ok(PhpValue::Null)
            }
            v => Err(format!("TypeError: {DB_POLYMORPHIC_FOREIGN_KEY}::setIDValue(): Argument #1 ($value) must be of type int, {} given", debug_type(v))),
        },
        _ => return None,
    })
}

/// DBPolymorphicForeignKey's overrides of DBField methods (with DBComposite's), for its subclasses
macro_rules! db_polymorphic_foreign_key_forward {
    () => {
        $crate::orm::field_type::db_composite::db_composite_forward!();

        fn exists(&self) -> bool {
            $crate::orm::field_type::db_composite::exists(self)
        }

        /// getValue(): null without a record to look up; the record itself needs the database
        /// ([`DBPolymorphicForeignKeyTrait::get_value_in`])
        fn get_value(&self) -> $crate::php_serialize::PhpValue {
            if let Err(e) = $crate::orm::field_type::db_polymorphic_foreign_key::DBPolymorphicForeignKeyTrait::get_id_value(self) {
                panic!("{e}");
            }
            $crate::php_serialize::PhpValue::Null
        }

        fn call_mut(&mut self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<Result<$crate::php_serialize::PhpValue, String>> {
            $crate::orm::field_type::db_polymorphic_foreign_key::call_mut(self, method, args)
        }

        /// scaffoldFormField(): none (scaffolding is done on the has_many end)
        fn scaffold_form_field(&self, _title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            None
        }
    };
}
pub(crate) use db_polymorphic_foreign_key_forward;

impl DBFieldTrait for DBPolymorphicForeignKey {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_POLYMORPHIC_FOREIGN_KEY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_POLYMORPHIC_FOREIGN_KEY, DB_COMPOSITE, DB_FIELD].contains(&class)
    }
    db_polymorphic_foreign_key_forward!();

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        call(self, method, args)
    }
}

impl DBCompositeTrait for DBPolymorphicForeignKey {
    fn composite(&self) -> &DBCompositeBase {
        &self.composite
    }
    fn composite_mut(&mut self) -> &mut DBCompositeBase {
        &mut self.composite
    }
}

impl DBPolymorphicForeignKeyTrait for DBPolymorphicForeignKey {}
