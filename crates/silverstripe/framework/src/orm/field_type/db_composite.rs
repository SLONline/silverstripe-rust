//! `SilverStripe\ORM\FieldType\DBComposite` – the abstract base of the fields stored in several
//! columns (`composite_db` config: field => spec, a column `<Name><Field>` each). The fields live in a
//! local record or in the DataObject the field is bound to. An abstract class: its properties are
//! [`DBCompositeBase`], its methods the defaults of [`DBCompositeTrait`] and, for the DBField methods
//! it overrides, the free functions here that DBMoney & co. forward to (`db_composite_forward!`).

use super::db_field::{create_object, DBFieldTrait, DBIndexable, Record};
use crate::core::config::config::Config;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::orm::data_object::DataObject;
use crate::orm::queries::sql_select::SQLSelect;
use crate::php_serialize::{Key, PhpValue};

/// DBComposite::class
pub const DB_COMPOSITE: &str = "SilverStripe\\ORM\\FieldType\\DBComposite";

/// protected array|ModelData $record: the local values or the bound DataObject (owned here; take it
/// back with [`DBCompositeTrait::bound_record_mut`])
#[derive(Clone, Debug)]
pub enum CompositeRecord {
    /// The local values (field => value) of an unbound composite.
    Local(Vec<(String, PhpValue)>),
    /// The DataObject the composite is bound to.
    Bound(Box<DataObject>),
}

/// DBComposite's properties
#[derive(Clone, Debug)]
pub struct DBCompositeBase {
    /// protected bool $isChanged
    pub is_changed: bool,
    /// protected array|ModelData $record
    pub record: CompositeRecord,
}

impl Default for DBCompositeBase {
    fn default() -> Self {
        DBCompositeBase { is_changed: false, record: CompositeRecord::Local(vec![]) }
    }
}

/// DBComposite's own methods
pub trait DBCompositeTrait: DBFieldTrait {
    /// The DBComposite properties of the implementor.
    fn composite(&self) -> &DBCompositeBase;
    /// The DBComposite properties of the implementor, mutable.
    fn composite_mut(&mut self) -> &mut DBCompositeBase;

    /// compositeDatabaseFields(): the `composite_db` config (field => spec)
    fn composite_database_fields(&self) -> Vec<(String, String)> {
        Config::for_class(self.class()).get_string_map("composite_db")
    }

    /// isChanged(): the local flag, or whether the bound record changed one of the columns
    fn is_changed(&self) -> bool {
        match &self.composite().record {
            // When unbound, use the local changed flag
            CompositeRecord::Local(_) => self.composite().is_changed,
            // Defer to parent record
            CompositeRecord::Bound(r) => {
                let name = self.get_name();
                self.composite_database_fields().iter().any(|(f, _)| r.is_changed(Some(&format!("{name}{f}")), 1))
            }
        }
    }

    /// bindTo($dataObject)
    fn bind_to(&mut self, data_object: DataObject) {
        self.composite_mut().record = CompositeRecord::Bound(Box::new(data_object));
    }

    /// the bound DataObject (the one setField() writes into)
    fn bound_record_mut(&mut self) -> Option<&mut DataObject> {
        match &mut self.composite_mut().record {
            CompositeRecord::Bound(r) => Some(r),
            CompositeRecord::Local(_) => None,
        }
    }

    /// getField($fieldName)
    fn get_field(&self, field_name: &str) -> PhpValue {
        // Skip invalid fields
        if !self.has_field(field_name) {
            return PhpValue::Null;
        }
        match &self.composite().record {
            // Check bound object
            CompositeRecord::Bound(r) => r.get_field(&format!("{}{field_name}", self.get_name())),
            // Check local record (isset(): null is not set)
            CompositeRecord::Local(l) => l.iter().find(|(k, _)| k == field_name).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null),
        }
    }

    /// hasField($fieldName)
    fn has_field(&self, field_name: &str) -> bool {
        self.composite_database_fields().iter().any(|(f, _)| f == field_name)
    }

    /// setField($fieldName, $value, $markChanged = true); Err is the InvalidArgumentException of an
    /// unknown field
    fn set_field(&mut self, field_name: &str, value: PhpValue, mark_changed: bool) -> Result<(), String> {
        if !self.has_field(field_name) {
            return Err(format!(
                "InvalidArgumentException: Field {field_name} does not exist. If this was accessed via a dynamic property then call setDynamicData() instead."
            ));
        }
        // Set changed
        if mark_changed {
            self.composite_mut().is_changed = true;
        }
        let key = format!("{}{field_name}", self.get_name());
        match &mut self.composite_mut().record {
            // Set bound object
            CompositeRecord::Bound(r) => r.set_field(&key, value),
            // Set local record
            CompositeRecord::Local(l) => match l.iter_mut().find(|(k, _)| k == field_name) {
                Some(e) => e.1 = value,
                None => l.push((field_name.to_string(), value)),
            },
        }
        Ok(())
    }

    /// dbObject($field): the composite field as its own DBField, named `<Name><Field>`
    fn db_object(&self, field: &str) -> Option<Box<dyn DBFieldTrait>> {
        let (_, spec) = self.composite_database_fields().into_iter().find(|(f, _)| f == field)?;
        // Build nested field
        let key = format!("{}{field}", self.get_name());
        let mut field_object = create_object(&spec, Some(&key)).unwrap_or_else(|e| panic!("{e}"));
        field_object.set_value(self.get_field(field), None, false);
        Some(field_object)
    }

    /// castingHelper($field): the spec of a composite field
    fn casting_helper(&self, field: &str) -> Option<String> {
        self.composite_database_fields().into_iter().find(|(f, _)| f == field).map(|(_, s)| s)
    }
}

/// DBComposite::writeToManipulation(): each composite field's
pub fn write_to_manipulation<T: DBCompositeTrait + ?Sized>(this: &T, fields: &mut Vec<(String, PhpValue)>) {
    for (field, _) in this.composite_database_fields() {
        // Write sub-manipulation
        if let Some(o) = this.db_object(&field) {
            o.write_to_manipulation(fields);
        }
    }
}

/// DBComposite::addToQuery(): selects each composite column
pub fn add_to_query<T: DBCompositeTrait + ?Sized>(this: &T, query: &mut SQLSelect) {
    for (field, _) in this.composite_database_fields() {
        let key = format!("{}{field}", this.get_name());
        match this.get_table().filter(|t| !t.is_empty()) {
            Some(table) => {
                query.select_field(&format!("\"{table}\".\"{key}\""), Some(&key));
            }
            None => {
                query.select_field(&format!("\"{key}\""), Some(&key));
            }
        }
    }
}

/// DBComposite::exists(): all composite fields exist
pub fn exists<T: DBCompositeTrait + ?Sized>(this: &T) -> bool {
    this.composite_database_fields().iter().all(|(field, _)| this.db_object(field).is_some_and(|o| o.exists()))
}

/// DBComposite::requireField(): a column for each composite field (its spec as is)
pub fn require_field<T: DBCompositeTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let table = this.get_table().unwrap_or_default();
    for (field, spec) in this.composite_database_fields() {
        let key = format!("{}{field}", this.get_name());
        sm.require_field(&table, &key, &FieldSpec::Str(spec));
    }
}

/// DBComposite::setValue(): the fields from another composite or an array, then from the record's
/// `<Name><Field>` keys; a DataObject record binds the field
pub fn set_value<T: DBCompositeTrait + ?Sized>(this: &mut T, value: &PhpValue, other: Option<&dyn DBCompositeTrait>, record: Option<Record>, mark_changed: bool) {
    this.composite_mut().is_changed = mark_changed;
    // When given a dataobject, bind this field to that
    let mut row = None;
    match record {
        Some(Record::Model(r)) => this.bind_to(r.clone()),
        Some(Record::Array(a)) => row = Some(a),
        None => {}
    }
    for (field, _) in this.composite_database_fields() {
        if let Some(o) = other {
            // Check if saving from another composite field
            let _ = this.set_field(&field, o.get_field(&field), true);
        } else if let Some(v) = isset_key(value, &field) {
            // Check if saving from an array
            let _ = this.set_field(&field, v, true);
        }
        // Load from $record
        let key = format!("{}{field}", this.get_name());
        if let Some(v) = row.and_then(|r| r.iter().find(|(k, _)| *k == Key::from_str(&key)).map(|(_, v)| v.clone())).filter(|v| !v.is_null()) {
            let _ = this.set_field(&field, v, true);
        }
    }
}

/// `isset($value[$field])` of an array (or a string offset)
fn isset_key(value: &PhpValue, field: &str) -> Option<PhpValue> {
    match value {
        PhpValue::Array(a) => a.iter().find(|(k, _)| *k == Key::from_str(field)).map(|(_, v)| v.clone()).filter(|v| !v.is_null()),
        _ => None,
    }
}

/// DBComposite::getValueForValidation() as the CompositeFieldValidator's children: the composite fields
pub fn validation_children<T: DBCompositeTrait + ?Sized>(this: &T) -> Vec<Box<dyn DBFieldTrait>> {
    this.composite_database_fields().iter().filter_map(|(f, _)| this.db_object(f)).collect()
}

/// DBComposite::saveInto(): each composite field into its `<Name><Field>` column
pub fn save_into<T: DBCompositeTrait + ?Sized>(this: &T, data_object: &mut DataObject) -> Result<(), String> {
    for (field, _) in this.composite_database_fields() {
        let key = format!("{}{field}", this.get_name());
        data_object.set_field(&key, this.get_field(&field));
    }
    Ok(())
}

/// DBComposite's public methods by name (then DBField's)
pub fn call<T: DBCompositeTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    let str_arg = |i: usize| args.get(i).map(|v| v.to_php_string()).unwrap_or_default();
    Some(match method {
        "compositedatabasefields" => {
            PhpValue::Array(this.composite_database_fields().into_iter().map(|(f, s)| (Key::Str(f), PhpValue::Str(s))).collect())
        }
        "ischanged" => PhpValue::Bool(this.is_changed()),
        // getIndexSpecs(): an empty array when not indexed
        "getindexspecs" if this.get_index_type().is_none() => PhpValue::Array(vec![]),
        "getfield" => this.get_field(&str_arg(0)),
        "hasfield" => PhpValue::Bool(this.has_field(&str_arg(0))),
        "castinghelper" => match this.casting_helper(&str_arg(0)) {
            Some(s) => PhpValue::Str(s),
            None => return super::db_field::parent::call(this, method, args),
        },
        _ => return super::db_field::parent::call(this, method, args),
    })
}

/// DBComposite's overrides of DBField methods, as trait methods forwarding to this module
macro_rules! db_composite_forward {
    () => {
        fn write_to_manipulation(&self, fields: &mut Vec<(String, $crate::php_serialize::PhpValue)>) {
            $crate::orm::field_type::db_composite::write_to_manipulation(self, fields)
        }
        fn add_to_query(&self, query: &mut $crate::orm::queries::sql_select::SQLSelect) {
            $crate::orm::field_type::db_composite::add_to_query(self, query)
        }
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_composite::require_field(self, sm)
        }
        fn set_value(&mut self, value: $crate::php_serialize::PhpValue, record: Option<$crate::orm::field_type::db_field::Record>, mark_changed: bool) {
            $crate::orm::field_type::db_composite::set_value(self, &value, None, record, mark_changed)
        }
        /// getValueForValidation(): the composite fields, which CompositeFieldValidator gets as
        /// [`validation_children`](DBFieldTrait::validation_children)
        fn get_value_for_validation(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::Null
        }
        fn validation_children(&self) -> Vec<Box<dyn $crate::orm::field_type::db_field::DBFieldTrait>> {
            $crate::orm::field_type::db_composite::validation_children(self)
        }
        fn save_into(&self, data_object: &mut $crate::orm::data_object::DataObject) -> Result<(), String> {
            $crate::orm::field_type::db_composite::save_into(self, data_object)
        }
        fn index_columns(&self) -> Vec<String> {
            let name = self.get_name();
            $crate::orm::field_type::db_composite::DBCompositeTrait::composite_database_fields(self).into_iter().map(|(f, _)| format!("{name}{f}")).collect()
        }
        fn scalar_value_only(&self) -> bool {
            false
        }
    };
}
pub(crate) use db_composite_forward;
