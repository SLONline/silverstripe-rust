//! SilverStripe\ORM\FieldType\DBClassName / DBClassNameVarchar (DBClassNameTrait, template methods): a
//! DBEnum / DBVarchar of class names with `ShortName`.

use std::rc::Rc;

use crate::core::class_info::ClassInfo;
use crate::view::dbfield::{nl2br, raw2xml, string_method, StrKind};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBClassName` / `DBClassNameVarchar` as a template value.
#[derive(Clone, Debug)]
pub struct DBClassName {
    /// the class name (None for null)
    pub value: Option<Rc<str>>,
    /// DBClassNameVarchar (DBVarchar methods) rather than DBClassName (a DBEnum)
    pub varchar: bool,
}

impl DBClassName {
    /// A field of `value`; `varchar` selects DBClassNameVarchar.
    pub fn new(value: Option<&str>, varchar: bool) -> Self {
        DBClassName { value: value.map(Rc::from), varchar }
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn raw(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }

    /// DBClassNameTrait::getShortName(): '' for an empty value or a class that doesn't exist
    pub fn get_short_name(&self) -> String {
        let v = self.raw();
        if v.is_empty() || !ClassInfo::exists(v) {
            return String::new();
        }
        ClassInfo::short_name(v)
    }
}

impl ViewData for DBClassName {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "exists" => Some(Value::Bool(self.exists())),
            "shortname" => Some(Value::text(self.get_short_name())),
            _ => string_method(if self.varchar { StrKind::Varchar } else { StrKind::String }, self.raw(), name, args, r),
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
