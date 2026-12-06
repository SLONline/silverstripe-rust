//! `SilverStripe\Model\ArrayData`: a ModelData of name/value pairs. getField() / hasField() take the name as
//! it is (PHP array keys), and so does a template step (`$Title` ≠ `$title`); lookup() without the original
//! name (Rust callers) matches it in any case.

use std::rc::Rc;

use crate::model::model_data::ModelData;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// The PHP class name `SilverStripe\Model\ArrayData`.
pub const CLASS: &str = "SilverStripe\\Model\\ArrayData";

/// `ArrayData`: the name/value pairs (in insertion order) and the embedded `ModelData` state.
#[derive(Default, Clone)]
pub struct ArrayData(pub Vec<(String, Value)>, pub ModelData);

impl ArrayData {
    /// new ArrayData($value)
    pub fn new<'a>(pairs: impl IntoIterator<Item = (&'a str, Value)>) -> ArrayData {
        Self::from_pairs(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// new ArrayData($value) of owned names
    pub fn from_pairs(pairs: Vec<(String, Value)>) -> ArrayData {
        ArrayData(pairs, ModelData::default())
    }

    /// as a template value
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// toMap()
    pub fn to_map(&self) -> &[(String, Value)] {
        &self.0
    }

    /// the value of a field, the name in any case (the template lookup)
    pub fn get_field(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }

    /// getField($fieldName): the value of the key as it is spelled
    pub fn get_field_exact(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// setField($fieldName, $value)
    pub fn set_field(&mut self, name: &str, value: Value) -> &mut Self {
        self.1.obj_cache_clear();
        match self.0.iter_mut().find(|(k, _)| k == name) {
            Some(e) => e.1 = value,
            None => self.0.push((name.to_string(), value)),
        }
        self
    }

    /// hasField($fieldName): `isset($this->array[$fieldName])` (a null value is not set)
    pub fn has_field(&self, name: &str) -> bool {
        self.get_field_exact(name).is_some_and(|v| !matches!(v, Value::Null))
    }
}

impl ArrayData {
    /// the methods of ArrayData a template calls
    fn method(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "getfield" => Some(args.first().and_then(|a| self.get_field_exact(&a.raw(r))).cloned().unwrap_or(Value::Null)),
            "hasfield" => Some(Value::Bool(args.first().is_some_and(|a| self.has_field(&a.raw(r))))),
            // toMap(): the array, which ViewLayerData casts to an ArrayData again
            "tomap" => Some(self.clone().value()),
            _ => None,
        }
    }
}

impl ViewData for ArrayData {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.method(name, args, r)
            .or_else(|| self.get_field(name).cloned())
            .or_else(|| self.1.get_failover().and_then(|f| f.call(name, args, r)))
    }

    /// ViewLayerData: the methods case-insensitively, then `isset($data->$name)` → hasField() of the key as the
    /// template spells it
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.method(name, args, r)
            .or_else(|| self.get_field_exact(orig).cloned())
            // ModelData::__get(): the failover
            .or_else(|| self.1.get_failover().and_then(|f| f.call_as(name, orig, args, r)))
    }

    fn model_data(&self) -> Option<&ModelData> {
        Some(&self.1)
    }

    /// forTemplate(): renderWith(getViewerTemplates()) – MissingTemplateException without a template
    fn for_template(&self, r: &Renderer) -> String {
        crate::model::model_data::for_template(self.clone().value(), CLASS, r)
    }

    /// exists(): `!empty($this->array)`
    fn exists(&self) -> bool {
        !self.0.is_empty()
    }

    fn class_name(&self) -> Option<String> {
        Some(CLASS.to_string())
    }

    fn debug_info(&self) -> Option<crate::model::model_data_debugger::DebugInfo> {
        Some(crate::model::model_data_debugger::DebugInfo {
            class: CLASS.to_string(),
            methods: crate::model::model_data_debugger::ARRAY_DATA_METHODS.iter().map(|m| m.to_string()).collect(),
            fields: Some(self.0.iter().map(|(k, _)| k.clone()).collect()),
        })
    }
}
