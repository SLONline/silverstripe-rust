//! `SilverStripe\ORM\FieldType\DBClassNameTrait` – a field holding a class name out of the subclasses
//! of a base class (DBClassName as an enum, DBClassNameVarchar as a varchar). The trait's properties
//! are [`ClassNameProps`], its methods the defaults of [`DBClassNameTrait`].

use super::db_field::{DBFieldTrait, Record};
use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::php_serialize::PhpValue;

/// DBClassNameTrait's properties
#[derive(Clone, Debug, Default)]
pub struct ClassNameProps {
    /// protected ?string $baseClass
    pub base_class: Option<String>,
    /// protected ?DataObject $record: only its class is used (baseDataClass($record))
    pub record_class: Option<String>,
}

/// DBClassNameTrait's methods
pub trait DBClassNameTrait: DBFieldTrait {
    /// The DBClassNameTrait properties of the implementor.
    fn class_name_props(&self) -> &ClassNameProps;
    /// The DBClassNameTrait properties of the implementor, mutable.
    fn class_name_props_mut(&mut self) -> &mut ClassNameProps;

    /// getBaseClass(): the explicit base class, else the record's or the table's base data class,
    /// else DataObject
    fn get_base_class(&self) -> String {
        // Use explicit base class
        if let Some(b) = self.class_name_props().base_class.as_ref().filter(|b| !b.is_empty() && *b != "0") {
            return b.clone();
        }
        // Default to the basename of the record
        if let Some(r) = &self.class_name_props().record_class {
            return DataObjectSchema::base_data_class(r);
        }
        // When building the db only the table is assigned
        if let Some(table_class) = self.get_table().and_then(|t| DataObjectSchema::table_class(&t)) {
            let base = DataObjectSchema::base_data_class(&table_class);
            if !base.is_empty() {
                return base;
            }
        }
        // Fallback to global default
        DATA_OBJECT.to_string()
    }

    /// getShortName()
    fn get_short_name(&self) -> String {
        let value = self.get_value();
        if value.is_empty() || !ClassInfo::exists(&value.to_php_string()) {
            return String::new();
        }
        ClassInfo::short_name(&value.to_php_string())
    }

    /// setBaseClass()
    fn set_base_class(&mut self, base_class: Option<String>) {
        self.class_name_props_mut().base_class = base_class;
    }

    /// getEnum(): the subclasses of the base class without DataObject
    fn class_name_enum(&self) -> Vec<String> {
        ClassInfo::subclasses_for(&self.get_base_class(), true).into_iter().filter(|c| !c.eq_ignore_ascii_case(DATA_OBJECT)).collect()
    }

    /// getDefaultClassName() (private): the base class's `default_classname`, else the first option
    fn get_default_class_name(&self) -> PhpValue {
        // Allow classes to set default class
        let base = self.get_base_class();
        let default = Config::for_class(&base)
            .get_string("default_classname")
            .or_else(|| DataObjectSchema::hooks(&base).and_then(|h| h.default_classname()).map(String::from));
        if let Some(d) = default.filter(|d| !d.is_empty() && ClassInfo::exists(d)) {
            return PhpValue::Str(d);
        }
        // Fallback to first option (reset() of an empty array is false)
        self.class_name_enum().into_iter().next().map(PhpValue::Str).unwrap_or(PhpValue::Bool(false))
    }
}

/// DBClassNameTrait::setValue(): the parent's setValue(), then the record kept when it is a DataObject
pub fn keep_record<T: DBClassNameTrait + ?Sized>(this: &mut T, record: Option<Record>) {
    if let Some(Record::Model(r)) = record {
        this.class_name_props_mut().record_class = Some(r.class().to_string());
    }
}

/// DBClassNameTrait's public methods by name
pub fn call<T: DBClassNameTrait + ?Sized>(this: &T, method: &str) -> Option<PhpValue> {
    Some(match method {
        "getbaseclass" => PhpValue::Str(this.get_base_class()),
        "getshortname" => PhpValue::Str(this.get_short_name()),
        "getenum" => PhpValue::list(this.class_name_enum().into_iter().map(PhpValue::Str).collect()),
        _ => return None,
    })
}
