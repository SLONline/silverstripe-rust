//! `SilverStripe\ORM\FieldType\DBCurrency` – a DBDecimal amount of money: `currency_symbol` config, the
//! symbol and thousands separators stripped on set, negative amounts in parentheses.

use super::db_decimal::{self, cast_value, db_decimal_forward, DBDecimal, DBDecimalTrait, DB_DECIMAL};
use super::db_field::{float_param, DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::core::config::config::Config;
use crate::forms::currency_field::CurrencyField;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::numeric_field::NumericField;
use crate::php_serialize::PhpValue;
use crate::view::field_type::number_format;
use crate::view::Engine;

/// DBCurrency::class
pub const DB_CURRENCY: &str = "SilverStripe\\ORM\\FieldType\\DBCurrency";

/// `SilverStripe\ORM\FieldType\DBCurrency`: an amount of money.
#[derive(Clone, Debug)]
pub struct DBCurrency {
    /// The DBDecimal properties (the PHP parent class).
    pub decimal: DBDecimal,
}

impl DBCurrency {
    /// __construct() (DBDecimal's)
    pub fn new(name: Option<&str>, whole_size: Option<i64>, decimal_size: Option<i64>, default_value: f64) -> DBCurrency {
        let mut f = DBCurrency { decimal: DBDecimal::alloc(name, whole_size, decimal_size, default_value) };
        f.init(vec![]);
        f
    }

    fn symbol(&self) -> String {
        Config::for_class(self.class()).get_string("currency_symbol").unwrap_or_default()
    }

    /// `$val` in parentheses when the value is negative (`$this->value < 0`)
    fn signed(&self, val: String) -> String {
        if lt_zero(&self.decimal.base.value) {
            return format!("({val})");
        }
        val
    }

    /// Whole(): the amount without decimals
    pub fn whole(&self) -> String {
        let v = float_param(&self.decimal.base.value, "abs()").abs();
        self.signed(format!("{}{}", self.symbol(), number_format(v, 0)))
    }
}

/// `$value < 0` (PHP 8 comparison)
fn lt_zero(v: &PhpValue) -> bool {
    match v {
        PhpValue::Int(i) => *i < 0,
        PhpValue::Float(f) => *f < 0.0,
        PhpValue::Str(s) if v.is_numeric() => PhpValue::Str(s.clone()).to_float() < 0.0,
        // a non-numeric string is compared with "0" as a string
        PhpValue::Str(s) => s.as_str() < "0",
        _ => false,
    }
}

impl DBDecimalTrait for DBCurrency {
    fn decimal(&self) -> &DBDecimal {
        &self.decimal
    }

    /// Nice(): the symbol and the amount with two decimals
    fn nice(&self) -> String {
        let v = float_param(&self.decimal.base.value, "abs()").abs();
        self.signed(format!("{}{}", self.symbol(), number_format(v, 2)))
    }
}

impl DBFieldTrait for DBCurrency {
    fn base(&self) -> &DBFieldBase {
        &self.decimal.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.decimal.base
    }
    fn class(&self) -> &'static str {
        DB_CURRENCY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_CURRENCY, DB_DECIMAL, DB_FIELD].contains(&class)
    }
    db_decimal_forward!(require_field, get_field_spec, null_value, prep_value_for_db, get_min_value, get_max_value, validator_arg);

    /// setValue(): a string without `$`, `,` and the symbol is cast when numeric, then DBDecimal's
    fn set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) {
        let mut value = value;
        if let PhpValue::Str(s) = &value {
            let symbol = self.symbol();
            let mut val = s.replace(['$', ','], "");
            if !symbol.is_empty() {
                val = val.replace(&symbol, "");
            }
            let val = PhpValue::Str(val);
            if val.is_numeric() {
                value = PhpValue::Float(val.to_float());
            }
        }
        self.decimal.base.value = cast_value(value);
    }

    /// scaffoldFormField(): a CurrencyField
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(CurrencyField::new(&self.get_name(), title, PhpValue::str(""), None)))
    }

    /// scaffoldSearchField(): a NumericField
    fn scaffold_search_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(NumericField::new(&self.get_name(), title, PhpValue::Null, None)))
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        match method {
            "whole" => Some(PhpValue::Str(self.whole())),
            _ => db_decimal::call(self, method, args),
        }
    }
}
