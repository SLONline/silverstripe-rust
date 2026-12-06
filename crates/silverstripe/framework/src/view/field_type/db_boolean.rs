//! SilverStripe\ORM\FieldType\DBBoolean (template methods). Template booleans (`Value::Bool`,
//! PHP bools cast by CastingService) are DBBoolean.

use crate::view::dbfield::field_method;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// `DBBoolean` as a template value (the wrapped bool).
#[derive(Clone, Copy, Debug)]
pub struct DBBoolean(pub bool);

impl DBBoolean {
    /// DBBoolean::setValue() / convertBooleanLikeValue() for DB values and strings
    pub fn from_str(value: &str) -> Self {
        DBBoolean(!matches!(value.to_ascii_lowercase().as_str(), "false" | "f" | "0" | ""))
    }

    /// The template value (`Value::Bool`).
    pub fn value(self) -> Value {
        Value::Bool(self.0)
    }

    /// DBBoolean::Nice()
    pub fn nice(&self, r: &Renderer) -> String {
        if self.0 {
            r.engine.translate("SilverStripe\\ORM\\FieldType\\DBBoolean.YESANSWER", "Yes")
        } else {
            r.engine.translate("SilverStripe\\ORM\\FieldType\\DBBoolean.NOANSWER", "No")
        }
    }

    /// DBBoolean::NiceAsBoolean()
    pub fn nice_as_boolean(&self) -> &'static str {
        if self.0 { "true" } else { "false" }
    }

    /// Template method call by lowercase name (`Nice`, `NiceAsBoolean`, `exists`, `JSON`, then the generic DBField methods).
    pub fn call(&self, name: &str, r: &Renderer) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice(r))),
            "niceasboolean" => Some(Value::text(self.nice_as_boolean())),
            "exists" => Some(Value::Bool(self.0)),
            // json_encode(true)
            "json" => Some(Value::text(self.nice_as_boolean())),
            _ => field_method(if self.0 { "1" } else { "" }, name),
        }
    }
}
