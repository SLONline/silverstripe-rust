//! `SilverStripe\ORM\FieldType\DBFloat` – a `float` column: ints and numeric strings cast to floats on set,
//! validated as a number that is not a string. DBDouble embeds it ([`DBFloatTrait`], `db_float_forward!`).


use super::db_field::{float_param, DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::numeric_field::NumericField;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::PhpValue;
use crate::view::field_type::{number_format, php_round};

/// DBFloat::class
pub const DB_FLOAT: &str = "SilverStripe\\ORM\\FieldType\\DBFloat";

/// `SilverStripe\ORM\FieldType\DBFloat`: a floating point number.
#[derive(Clone, Debug)]
pub struct DBFloat {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBFloat {
    /// __construct($name = null, $defaultVal = 0)
    pub fn new(name: Option<&str>, default_val: f64) -> DBFloat {
        let mut f = DBFloat::alloc(name, default_val);
        f.init(vec![]);
        f
    }

    /// the properties DBFloat::__construct() sets before DBField::__construct()
    pub fn alloc(name: Option<&str>, default_val: f64) -> DBFloat {
        let mut base = DBFieldBase::new(name);
        base.default_value = PhpValue::Float(default_val);
        DBFloat { base }
    }
}

/// DBFloat's own methods
pub trait DBFloatTrait: DBFieldTrait {
    /// Nice(): two decimals
    fn nice(&self) -> String {
        number_format(float_param(&self.base().value, "number_format()"), 2)
    }

    /// Round($precision = 3)
    fn round(&self, precision: i64) -> f64 {
        php_round(float_param(&self.base().value, "round()"), precision as i32)
    }

    /// NiceRound($precision = 3)
    fn nice_round(&self, precision: i64) -> String {
        number_format(self.round(precision), precision as i32)
    }
}

/// DBFloat::getFieldSpec()
pub fn get_field_spec<T: DBFloatTrait + ?Sized>(this: &T) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    FieldSpec::Arr { ty: "float".into(), parts: Parts { datatype: "float".into(), default, ..Default::default() }, generated: None }
}

/// DBFloat::requireField()
pub fn require_field<T: DBFloatTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = this.get_field_spec(sm).unwrap_or_else(|| get_field_spec(this));
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBFloat::scaffoldFormField(): a NumericField without the no-decimal restriction
pub fn scaffold_form_field<T: DBFloatTrait + ?Sized>(this: &T, title: Option<PhpValue>) -> Option<FieldRc> {
    let mut f = NumericField::new(&this.get_name(), title, PhpValue::Null, None);
    f.scale = None;
    Some(rc(f))
}

/// DBFloat::prepValueForDB(): the value itself when numeric
pub fn prep_value_for_db(value: &PhpValue) -> PhpValue {
    if *value == PhpValue::Bool(true) {
        return PhpValue::Int(1);
    }
    if value.is_empty() || !value.is_numeric() {
        return PhpValue::Int(0);
    }
    value.clone()
}

/// DBFloat's public methods by name (then DBField's)
pub fn call<T: DBFloatTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    // $precision ?? 0
    let precision = || args.first().map(|v| if v.is_null() { 0 } else { v.to_int() }).unwrap_or(3);
    Some(match method {
        "nice" => PhpValue::Str(this.nice()),
        "round" => PhpValue::Float(this.round(precision())),
        "niceround" => PhpValue::Str(this.nice_round(precision())),
        _ => return super::db_field::parent::call(this, method, args),
    })
}

/// DBFloat's overrides of DBField methods, for its subclasses
macro_rules! db_float_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_float::db_float_forward!(@ $m); )* };
    (@set_value) => {
        fn set_value(&mut self, value: $crate::php_serialize::PhpValue, _record: Option<$crate::orm::field_type::db_field::Record>, _mark_changed: bool) {
            self.base_mut().value = $crate::orm::field_type::db_decimal::cast_value(value);
        }
    };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_float::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, _sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_float::get_field_spec(self))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_float::scaffold_form_field(self, title)
        }
    };
    (@null_value) => {
        fn null_value(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::Float(0.0)
        }
    };
    (@prep_value_for_db) => {
        fn prep_value_for_db(&self, value: &$crate::php_serialize::PhpValue) -> $crate::php_serialize::PhpValue {
            $crate::orm::field_type::db_float::prep_value_for_db(value)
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
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_float::call(self, method, args)
        }
    };
}
pub(crate) use db_float_forward;

impl DBFieldTrait for DBFloat {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_FLOAT
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_FLOAT, DB_FIELD].contains(&class)
    }
    db_float_forward!(set_value, require_field, get_field_spec, scaffold_form_field, null_value, prep_value_for_db, get_min_value, get_max_value, call);
}

impl DBFloatTrait for DBFloat {}

