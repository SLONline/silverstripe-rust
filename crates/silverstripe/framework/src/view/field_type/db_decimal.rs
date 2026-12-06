//! SilverStripe\ORM\FieldType\DBDecimal (template methods)

use std::rc::Rc;

use super::{float_field_method, float_for_template, is_numeric, number_format, php_float_to_string, to_float};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// Decimal field (`Decimal(wholeSize, decimalSize)`, default 9,2); the value is a PHP float.
#[derive(Clone, Debug)]
pub struct DBDecimal {
    /// the value (None for null)
    pub value: Option<f64>,
    /// total number of digits (`wholeSize`)
    pub whole_size: i32,
    /// digits after the decimal point (`decimalSize`)
    pub decimal_size: i32,
}

impl DBDecimal {
    /// DBDecimal::__construct() + setValue()
    pub fn new(value: Option<f64>, whole_size: i32, decimal_size: i32) -> Self {
        DBDecimal { value, whole_size, decimal_size }
    }

    /// DBDecimal::setValue() – ints and numeric strings (DB column values) are cast to floats
    pub fn from_str(value: Option<&str>, whole_size: i32, decimal_size: i32) -> Self {
        let value = value.filter(|s| is_numeric(s)).map(to_float);
        DBDecimal::new(value, whole_size, decimal_size)
    }

    /// Template value
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn v(&self) -> f64 {
        self.value.unwrap_or(0.0)
    }

    /// DBDecimal::Nice()
    pub fn nice(&self) -> String {
        number_format(self.v(), self.decimal_size)
    }

    /// DBDecimal::Int()
    pub fn int(&self) -> i64 {
        self.v().floor() as i64
    }

    /// Methods shared by DBDecimal subclasses (DBCurrency, DBPercentage)
    pub(crate) fn method(&self, name: &str) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice())),
            "int" => Some(Value::Int(self.int())),
            "getwholesize" => Some(Value::Int(self.whole_size as i64)),
            "getdecimalsize" => Some(Value::Int(self.decimal_size as i64)),
            _ => match self.value {
                Some(v) => float_field_method(v, name),
                // RAW() is null
                None => crate::view::dbfield::field_method("", name),
            },
        }
    }

    pub(crate) fn raw(&self) -> String {
        self.value.map(php_float_to_string).unwrap_or_default()
    }

    pub(crate) fn template(&self) -> String {
        self.value.map(float_for_template).unwrap_or_default()
    }
}

impl ViewData for DBDecimal {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        self.method(name)
    }
    fn for_template(&self, _r: &Renderer) -> String {
        self.template()
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.raw())
    }
    fn exists(&self) -> bool {
        self.v() != 0.0
    }
}
