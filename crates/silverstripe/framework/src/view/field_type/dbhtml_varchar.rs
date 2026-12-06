//! SilverStripe\ORM\FieldType\DBHTMLVarchar (template methods) – DBVarchar holding HTML.

use std::rc::Rc;

use crate::view::dbfield::{string_method, StrKind};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBHTMLVarchar` as a template value (HTML, not escaped on output).
#[derive(Clone, Debug)]
pub struct DBHTMLVarchar {
    /// RAW() – shortcodes already parsed when the field processes them
    pub value: Option<Rc<str>>,
}

impl DBHTMLVarchar {
    /// A DBHTMLVarchar of `value`.
    pub fn new(value: Option<&str>) -> Self {
        DBHTMLVarchar { value: value.map(Rc::from) }
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn raw(&self) -> &str {
        self.value.as_deref().unwrap_or("")
    }
}

impl ViewData for DBHTMLVarchar {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "exists" => Some(Value::Bool(self.exists())),
            _ => string_method(StrKind::HtmlVarchar, self.raw(), name, args, r),
        }
    }
    /// DBHTMLVarchar::forTemplate() – RAW()
    fn for_template(&self, _r: &Renderer) -> String {
        self.raw().to_string()
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.raw().to_string())
    }
    fn exists(&self) -> bool {
        !self.raw().is_empty()
    }
}
