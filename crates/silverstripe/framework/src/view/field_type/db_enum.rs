//! SilverStripe\ORM\FieldType\DBEnum (template methods) – a DBString limited to its options.

use std::rc::Rc;

use crate::view::dbfield::{nl2br, raw2xml, string_method, StrKind};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBEnum` as a template value.
#[derive(Clone, Debug)]
pub struct DBEnum {
    /// the selected option (None for null)
    pub value: Option<Rc<str>>,
}

impl DBEnum {
    /// A DBEnum of `value`.
    pub fn new(value: Option<&str>) -> Self {
        DBEnum { value: value.map(Rc::from) }
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn raw(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }
}

impl ViewData for DBEnum {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "exists" => Some(Value::Bool(self.exists())),
            _ => string_method(StrKind::String, self.raw(), name, args, r),
        }
    }
    /// DBString::forTemplate()
    fn for_template(&self, _r: &Renderer) -> String {
        nl2br(&raw2xml(self.raw()))
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.raw().to_string())
    }
    /// DBString::exists()
    fn exists(&self) -> bool {
        !self.raw().is_empty()
    }
}
