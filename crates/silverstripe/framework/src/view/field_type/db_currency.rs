//! SilverStripe\ORM\FieldType\DBCurrency (template methods)

use std::rc::Rc;

use super::{is_numeric, number_format, to_float, DBDecimal};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// DBCurrency extends DBDecimal (Decimal(9,2) with a currency symbol)
#[derive(Clone, Debug)]
pub struct DBCurrency {
    /// the underlying Decimal(9,2)
    pub decimal: DBDecimal,
}

impl DBCurrency {
    /// DBCurrency.currency_symbol
    pub const CURRENCY_SYMBOL: &'static str = "$";

    /// A DBCurrency (Decimal(9,2)) of `value`.
    pub fn new(value: Option<f64>) -> Self {
        DBCurrency { decimal: DBDecimal::new(value, 9, 2) }
    }

    /// DBCurrency::setValue() – strips the currency symbol and thousand separators
    pub fn from_str(value: Option<&str>) -> Self {
        let value = value.and_then(|s| {
            let v = s.replace(['$', ','], "").replace(Self::CURRENCY_SYMBOL, "");
            // non-numeric strings stay strings (DBDecimal::setValue keeps them); they format as 0
            if is_numeric(&v) { Some(to_float(&v)) } else { None }
        });
        DBCurrency::new(value)
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    fn format(&self, decimals: i32) -> String {
        let v = self.decimal.value.unwrap_or(0.0);
        let val = format!("{}{}", Self::CURRENCY_SYMBOL, number_format(v.abs(), decimals));
        if v < 0.0 { format!("({val})") } else { val }
    }

    /// DBCurrency::Nice()
    pub fn nice(&self) -> String {
        self.format(2)
    }

    /// DBCurrency::Whole()
    pub fn whole(&self) -> String {
        self.format(0)
    }
}

impl ViewData for DBCurrency {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "nice" => Some(Value::text(self.nice())),
            "whole" => Some(Value::text(self.whole())),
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
