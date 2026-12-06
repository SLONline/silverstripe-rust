//! `SilverStripe\ORM\FieldType\DBPercentage` – a DBDecimal fraction between 0 and 1 with `precision`
//! decimals (4 by default), shown as a percentage.

use super::db_decimal::{db_decimal_forward, DBDecimal, DBDecimalTrait, DB_DECIMAL};
use super::db_field::{float_param, DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::field_type::number_format;

/// DBPercentage::class
pub const DB_PERCENTAGE: &str = "SilverStripe\\ORM\\FieldType\\DBPercentage";

/// `SilverStripe\ORM\FieldType\DBPercentage`: a fraction shown as a percentage.
#[derive(Clone, Debug)]
pub struct DBPercentage {
    /// The DBDecimal properties (the PHP parent class).
    pub decimal: DBDecimal,
}

impl DBPercentage {
    /// __construct($name = null, $precision = 4): a Decimal(precision + 1, precision)
    pub fn new(name: Option<&str>, precision: i64) -> DBPercentage {
        let precision = if precision == 0 { 4 } else { precision };
        let mut f = DBPercentage { decimal: DBDecimal::alloc(name, Some(precision + 1), Some(precision), 0.0) };
        f.init(vec![]);
        f
    }
}

impl DBDecimalTrait for DBPercentage {
    fn decimal(&self) -> &DBDecimal {
        &self.decimal
    }

    /// Nice(): the value times 100 with two decimals less, and `%`
    fn nice(&self) -> String {
        let v = float_param(&self.decimal.base.value, "number_format()") * 100.0;
        number_format(v, (self.decimal.decimal_size - 2) as i32) + "%"
    }
}

impl DBFieldTrait for DBPercentage {
    fn base(&self) -> &DBFieldBase {
        &self.decimal.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.decimal.base
    }
    fn class(&self) -> &'static str {
        DB_PERCENTAGE
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_PERCENTAGE, DB_DECIMAL, DB_FIELD].contains(&class)
    }
    db_decimal_forward!(set_value, require_field, get_field_spec, scaffold_form_field, null_value, prep_value_for_db, validator_arg, call);

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::Float(0.0)
    }

    /// getMaxValue()
    fn get_max_value(&self) -> PhpValue {
        PhpValue::Float(1.0)
    }
}
