//! `SilverStripe\ORM\FieldType\DBDecimal` – a `decimal(wholeSize,decimalSize)` number (9,2 by default):
//! ints and numeric strings cast to floats on set, whole numbers written as ints. DBCurrency and
//! DBPercentage embed it and take its methods through [`DBDecimalTrait`] and `db_decimal_forward!`.

use super::db_field::{float_param, DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::numeric_field::NumericField;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::PhpValue;
use crate::view::field_type::{number_format, php_round};

/// DBDecimal::class
pub const DB_DECIMAL: &str = "SilverStripe\\ORM\\FieldType\\DBDecimal";

/// `SilverStripe\ORM\FieldType\DBDecimal`: a fixed point number.
#[derive(Clone, Debug)]
pub struct DBDecimal {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// protected int $wholeSize
    pub whole_size: i64,
    /// protected int $decimalSize
    pub decimal_size: i64,
}

impl DBDecimal {
    /// __construct($name = null, $wholeSize = 9, $decimalSize = 2, $defaultValue = 0.0)
    pub fn new(name: Option<&str>, whole_size: Option<i64>, decimal_size: Option<i64>, default_value: f64) -> DBDecimal {
        let mut f = DBDecimal::alloc(name, whole_size, decimal_size, default_value);
        f.init(vec![]);
        f
    }

    /// the properties DBDecimal::__construct() sets before DBField::__construct()
    pub fn alloc(name: Option<&str>, whole_size: Option<i64>, decimal_size: Option<i64>, default_value: f64) -> DBDecimal {
        let whole_size = whole_size.unwrap_or(9);
        let decimal_size = decimal_size.unwrap_or(2);
        let mut base = DBFieldBase::new(name);
        base.default_value = PhpValue::Float(php_round(default_value, decimal_size as i32));
        DBDecimal { base, whole_size, decimal_size }
    }
}

/// DBDecimal's own methods
pub trait DBDecimalTrait: DBFieldTrait {
    /// The embedded DBDecimal properties.
    fn decimal(&self) -> &DBDecimal;

    /// Nice(): number_format() with the decimal size
    fn nice(&self) -> String {
        number_format(float_param(&self.base().value, "number_format()"), self.decimal().decimal_size as i32)
    }

    /// Int(): floor() of the value
    fn int(&self) -> i64 {
        float_param(&self.base().value, "floor()").floor() as i64
    }

    /// getWholeSize()
    fn get_whole_size(&self) -> i64 {
        self.decimal().whole_size
    }

    /// getDecimalSize()
    fn get_decimal_size(&self) -> i64 {
        self.decimal().decimal_size
    }
}

/// DBDecimal::getFieldSpec()
pub fn get_field_spec<T: DBDecimalTrait + ?Sized>(this: &T) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    let precision = format!("{},{}", this.get_whole_size(), this.get_decimal_size());
    FieldSpec::Arr { ty: "decimal".into(), parts: Parts { datatype: "decimal".into(), precision: Some(precision), default, ..Default::default() }, generated: None }
}

/// DBDecimal::requireField()
pub fn require_field<T: DBDecimalTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = this.get_field_spec(sm).unwrap_or_else(|| get_field_spec(this));
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBDecimal::setValue() / DBFloat::setValue(): ints and numeric strings cast to floats
pub fn cast_value(value: PhpValue) -> PhpValue {
    match &value {
        PhpValue::Int(i) => PhpValue::Float(*i as f64),
        PhpValue::Str(s) if value.is_numeric() => PhpValue::Float(PhpValue::Str(s.clone()).to_float()),
        _ => value,
    }
}

/// DBDecimal::scaffoldFormField(): a NumericField with the decimal size as its scale
pub fn scaffold_form_field<T: DBDecimalTrait + ?Sized>(this: &T, title: Option<PhpValue>) -> Option<FieldRc> {
    let mut f = NumericField::new(&this.get_name(), title, PhpValue::Null, None);
    f.scale = Some(this.get_decimal_size());
    Some(rc(f))
}

/// DBDecimal::prepValueForDB(): a whole number as an int
pub fn prep_value_for_db(value: &PhpValue) -> PhpValue {
    if *value == PhpValue::Bool(true) {
        return PhpValue::Float(1.0);
    }
    if value.is_empty() || !value.is_numeric() {
        return PhpValue::Float(0.0);
    }
    let f = value.to_float();
    if (f - value.to_int() as f64).abs() < f64::EPSILON {
        return PhpValue::Int(value.to_int());
    }
    PhpValue::Float(f)
}

/// DBDecimal's public methods by name (then DBField's)
pub fn call<T: DBDecimalTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    Some(match method {
        "nice" => PhpValue::Str(this.nice()),
        "int" => PhpValue::Int(this.int()),
        "getwholesize" => PhpValue::Int(this.get_whole_size()),
        "getdecimalsize" => PhpValue::Int(this.get_decimal_size()),
        _ => return super::db_field::parent::call(this, method, args),
    })
}

/// DBDecimal's arg calls (`getWholeSize`, `getDecimalSize`) and DBField's
pub fn validator_arg<T: DBDecimalTrait + ?Sized>(this: &T, method: &str) -> Option<PhpValue> {
    match method {
        "getwholesize" => Some(PhpValue::Int(this.get_whole_size())),
        "getdecimalsize" => Some(PhpValue::Int(this.get_decimal_size())),
        _ => super::db_field::parent::validator_arg(this, method),
    }
}

/// DBDecimal's overrides of DBField methods, for its subclasses
macro_rules! db_decimal_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_decimal::db_decimal_forward!(@ $m); )* };
    (@set_value) => {
        fn set_value(&mut self, value: $crate::php_serialize::PhpValue, _record: Option<$crate::orm::field_type::db_field::Record>, _mark_changed: bool) {
            self.base_mut().value = $crate::orm::field_type::db_decimal::cast_value(value);
        }
    };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_decimal::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, _sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_decimal::get_field_spec(self))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_decimal::scaffold_form_field(self, title)
        }
    };
    (@null_value) => {
        fn null_value(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::Float(0.0)
        }
    };
    (@prep_value_for_db) => {
        fn prep_value_for_db(&self, value: &$crate::php_serialize::PhpValue) -> $crate::php_serialize::PhpValue {
            $crate::orm::field_type::db_decimal::prep_value_for_db(value)
        }
    };
    (@get_min_value) => {
        fn get_min_value(&self) -> $crate::php_serialize::PhpValue {
            // PHP_FLOAT_MIN
            $crate::php_serialize::PhpValue::Float(f64::MIN_POSITIVE)
        }
    };
    (@get_max_value) => {
        fn get_max_value(&self) -> $crate::php_serialize::PhpValue {
            // PHP_FLOAT_MAX
            $crate::php_serialize::PhpValue::Float(f64::MAX)
        }
    };
    (@validator_arg) => {
        fn validator_arg(&self, method: &str) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_decimal::validator_arg(self, method)
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_decimal::call(self, method, args)
        }
    };
}
pub(crate) use db_decimal_forward;

impl DBFieldTrait for DBDecimal {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_DECIMAL
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_DECIMAL, DB_FIELD].contains(&class)
    }
    db_decimal_forward!(set_value, require_field, get_field_spec, scaffold_form_field, null_value, prep_value_for_db, get_min_value, get_max_value, validator_arg, call);
}

impl DBDecimalTrait for DBDecimal {
    fn decimal(&self) -> &DBDecimal {
        self
    }
}
