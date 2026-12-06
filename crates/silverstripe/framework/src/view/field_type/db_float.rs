//! SilverStripe\ORM\FieldType\DBFloat (template methods); PHP floats are cast to DBFloat.

use std::rc::Rc;

use super::{float_field_method, float_for_template, is_numeric, number_format, php_float_to_string, php_round, to_float};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBFloat` as a template value.
#[derive(Clone, Debug)]
pub struct DBFloat {
    /// the value (None for null)
    pub value: Option<f64>,
}

impl DBFloat {
    /// A DBFloat of `value`.
    pub fn new(value: Option<f64>) -> Self {
        DBFloat { value }
    }

    /// DBFloat::setValue() – numeric strings (DB column values) are cast to floats
    pub fn from_str(value: Option<&str>) -> Self {
        DBFloat::new(value.filter(|s| is_numeric(s)).map(to_float))
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn v(&self) -> f64 {
        self.value.unwrap_or(0.0)
    }

    /// DBFloat::Nice()
    pub fn nice(&self) -> String {
        number_format(self.v(), 2)
    }

    /// DBFloat::Round()
    pub fn round(&self, precision: i32) -> f64 {
        php_round(self.v(), precision)
    }

    /// DBFloat::NiceRound()
    pub fn nice_round(&self, precision: i32) -> String {
        number_format(php_round(self.v(), precision), precision)
    }
}

fn precision(args: &[Value], r: &Renderer) -> i32 {
    match args.first() {
        None | Some(Value::Null) => 3,
        Some(Value::Int(i)) => *i as i32,
        Some(v) => v.raw(r).trim().parse::<f64>().map(|f| f as i32).unwrap_or(0),
    }
}

impl ViewData for DBFloat {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice())),
            // returns a float – cast to DBFloat again
            "round" => Some(DBFloat::new(Some(self.round(precision(args, r)))).value()),
            "niceround" => Some(Value::text(self.nice_round(precision(args, r)))),
            _ => match self.value {
                Some(v) => float_field_method(v, name),
                None => crate::view::dbfield::field_method("", name),
            },
        }
    }
    fn for_template(&self, _r: &Renderer) -> String {
        self.value.map(float_for_template).unwrap_or_default()
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.value.map(php_float_to_string).unwrap_or_default())
    }
    fn exists(&self) -> bool {
        self.v() != 0.0
    }
}
