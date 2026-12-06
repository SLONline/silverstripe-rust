//! SilverStripe\ORM\FieldType\DBPercentage (template methods)

use std::rc::Rc;

use super::{number_format, DBDecimal};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// DBPercentage extends DBDecimal – `Percentage(precision)` is Decimal(precision + 1, precision)
#[derive(Clone, Debug)]
pub struct DBPercentage {
    /// the underlying Decimal(precision + 1, precision)
    pub decimal: DBDecimal,
}

impl DBPercentage {
    /// DBPercentage::__construct() – precision defaults to 4
    pub fn new(value: Option<f64>, precision: i32) -> Self {
        let precision = if precision == 0 { 4 } else { precision };
        DBPercentage { decimal: DBDecimal::new(value, precision + 1, precision) }
    }

    /// `DBPercentage::setValue()` from a DB string (precision 0 means the default 4).
    pub fn from_str(value: Option<&str>, precision: i32) -> Self {
        let precision = if precision == 0 { 4 } else { precision };
        DBPercentage { decimal: DBDecimal::from_str(value, precision + 1, precision) }
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// DBPercentage::Nice()
    pub fn nice(&self) -> String {
        number_format(self.decimal.value.unwrap_or(0.0) * 100.0, self.decimal.decimal_size - 2) + "%"
    }
}

impl ViewData for DBPercentage {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice())),
            _ => self.decimal.method(name),
        }
    }
    fn for_template(&self, _r: &Renderer) -> String {
        self.decimal.template()
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.decimal.raw())
    }
    fn exists(&self) -> bool {
        self.decimal.value.unwrap_or(0.0) != 0.0
    }
}
