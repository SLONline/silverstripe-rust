//! `SilverStripe\Model\List\Map` – a key => value view of a list (`$List.map('ID', 'Title')`).

use std::rc::Rc;

use super::array_list::{extract_value, ArrayList};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `Map`: (key, value) pairs read from a list's items, plus `unshift()` / `push()` extras.
pub struct Map {
    /// unshift() extras, the list's (key, value) pairs, push() extras – getIterator() order, duplicate keys kept
    pairs: Vec<(Value, Value)>,
}

impl Map {
    /// new Map($list, $keyField, $valueField)
    pub fn new(list: &ArrayList, key_field: &str, value_field: &str, r: &Renderer) -> Self {
        let pairs = list.items.iter().map(|i| (extract_value(i, key_field, r), extract_value(i, value_field, r))).collect();
        Map { pairs }
    }

    /// unshift($key, $value)
    pub fn unshift(&mut self, key: Value, value: Value) {
        self.pairs.insert(0, (key, value));
    }

    /// push($key, $value)
    pub fn push(&mut self, key: Value, value: Value) {
        self.pairs.push((key, value));
    }

    /// As a template value.
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// The (key, value) pairs in iteration order (duplicate keys kept).
    pub fn pairs(&self) -> &[(Value, Value)] {
        &self.pairs
    }

    /// `count()`: the number of pairs (duplicate keys counted).
    pub fn count(&self) -> usize {
        self.pairs.len()
    }

    /// toArray(): later keys overwrite earlier ones, the first position is kept
    pub fn to_array(&self, r: &Renderer) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = vec![];
        for (k, v) in &self.pairs {
            let k = k.raw(r);
            match out.iter_mut().find(|(e, _)| *e == k) {
                Some(e) => e.1 = v.clone(),
                None => out.push((k, v.clone())),
            }
        }
        out
    }
}

impl ViewData for Map {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "count" => Some(Value::Int(self.count() as i64)),
            _ => None,
        }
    }
    /// Map is no ModelData
    fn is_model_data(&self) -> bool {
        false
    }
    /// `<% loop $Map %>`: the values (the keys are not exposed to the template)
    fn items(&self) -> Option<Vec<Value>> {
        Some(self.pairs.iter().map(|(_, v)| Value::Obj(Rc::new(CastScalar(v.clone())))).collect())
    }
}

/// A scalar loop item: ViewLayerData casts it with CastingService by PHP type (integer → DBInt, boolean →
/// DBBoolean, string / null → DBText); `$Value` (DBField::getValue()) is cast the same way again.
struct CastScalar(Value);

impl CastScalar {
    fn text(&self, r: &Renderer) -> Value {
        match &self.0 {
            Value::Int(_) | Value::Bool(_) | Value::Obj(_) | Value::List(_) => self.0.clone(),
            v => Value::text(v.raw(r)),
        }
    }
}

impl ViewData for CastScalar {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            // `$Value` is getValue(); `$Me` the cast item itself (ViewLayerData::META_DATA_NAMES)
            "value" | "me" => Some(self.text(r)),
            _ => self.text(r).call(name, args, r),
        }
    }
    fn for_template(&self, r: &Renderer) -> String {
        self.text(r).output(r)
    }
    fn raw_value(&self, r: &Renderer) -> Option<String> {
        Some(self.0.raw(r))
    }
    fn exists(&self) -> bool {
        self.0.truthy()
    }
}
