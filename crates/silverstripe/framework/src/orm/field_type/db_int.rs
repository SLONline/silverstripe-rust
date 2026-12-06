//! `SilverStripe\ORM\FieldType\DBInt` – a 32 bit integer (`int(11)` column): string ints cast on set, 0 as
//! the null value. DBBigInt, DBForeignKey and DBPrimaryKey embed it and take its methods through
//! [`DBIntTrait`] and `db_int_forward!`.

use super::db_field::{filter_validate_int, float_param, DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::numeric_field::NumericField;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::PhpValue;

/// DBInt::class
pub const DB_INT: &str = "SilverStripe\\ORM\\FieldType\\DBInt";

/// `SilverStripe\ORM\FieldType\DBInt`: a 32 bit integer.
#[derive(Clone, Debug)]
pub struct DBInt {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBInt {
    /// __construct($name = null, $defaultVal = 0)
    pub fn new(name: Option<&str>, default_val: i64) -> DBInt {
        let mut f = DBInt::alloc(name, default_val);
        f.init(vec![]);
        f
    }

    /// the properties DBInt::__construct() sets before DBField::__construct()
    pub fn alloc(name: Option<&str>, default_val: i64) -> DBInt {
        let mut base = DBFieldBase::new(name);
        base.default_value = PhpValue::Int(default_val);
        DBInt { base }
    }
}

/// DBInt's own methods
pub trait DBIntTrait: DBFieldTrait {
    /// protected const MIN_INT
    fn min_int(&self) -> &'static str {
        "-2147483648"
    }

    /// protected const MAX_INT
    fn max_int(&self) -> &'static str {
        "2147483647"
    }

    /// Formatted(): number_format() of the value
    fn formatted(&self) -> String {
        crate::view::field_type::number_format(float_param(&self.base().value, "number_format()"), 0)
    }

    /// Nice(): `sprintf('%d', $this->value)`
    fn nice(&self) -> String {
        self.base().value.to_int().to_string()
    }
}

/// DBInt::setValue(): string ints cast when they fit a PHP int
pub fn set_value<T: DBIntTrait + ?Sized>(this: &mut T, value: PhpValue) {
    this.base_mut().value = value.clone();
    // Cast string ints if they're valid
    if let PhpValue::Str(s) = &value {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        if RE.get_or_init(|| regex::Regex::new(r"^-?\d+$").unwrap()).is_match(s) {
            // filter_var() is false when it overflows a PHP int
            if let Some(i) = filter_validate_int(s) {
                this.base_mut().value = PhpValue::Int(i);
            }
        }
    }
}

/// DBInt::getFieldSpec()
pub fn get_field_spec<T: DBIntTrait + ?Sized>(this: &T) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    FieldSpec::Arr { ty: "int".into(), parts: Parts { datatype: "int".into(), precision: Some("11".into()), default, ..Default::default() }, generated: None }
}

/// DBInt::requireField()
pub fn require_field<T: DBIntTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = this.get_field_spec(sm).unwrap_or_else(|| get_field_spec(this));
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBInt::scaffoldFormField(): a NumericField
pub fn scaffold_form_field<T: DBIntTrait + ?Sized>(this: &T, title: Option<PhpValue>) -> Option<FieldRc> {
    Some(rc(NumericField::new(&this.get_name(), title, PhpValue::Null, None)))
}

/// DBInt::prepValueForDB()
pub fn prep_value_for_db(value: &PhpValue) -> PhpValue {
    if *value == PhpValue::Bool(true) {
        return PhpValue::Int(1);
    }
    if value.is_empty() || !value.is_numeric() {
        return PhpValue::Int(0);
    }
    PhpValue::Int(value.to_int())
}

/// DBInt's public methods by name (then DBField's)
pub fn call<T: DBIntTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    Some(match method {
        "formatted" => PhpValue::Str(this.formatted()),
        "nice" => PhpValue::Str(this.nice()),
        _ => return super::db_field::parent::call(this, method, args),
    })
}

/// DBInt's overrides of DBField methods, for its subclasses
macro_rules! db_int_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_int::db_int_forward!(@ $m); )* };
    (@set_value) => {
        fn set_value(&mut self, value: $crate::php_serialize::PhpValue, _record: Option<$crate::orm::field_type::db_field::Record>, _mark_changed: bool) {
            $crate::orm::field_type::db_int::set_value(self, value)
        }
    };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_int::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, _sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_int::get_field_spec(self))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, _e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_int::scaffold_form_field(self, title)
        }
    };
    (@null_value) => {
        fn null_value(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::Int(0)
        }
    };
    (@prep_value_for_db) => {
        fn prep_value_for_db(&self, value: &$crate::php_serialize::PhpValue) -> $crate::php_serialize::PhpValue {
            $crate::orm::field_type::db_int::prep_value_for_db(value)
        }
    };
    (@get_min_value) => {
        fn get_min_value(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::str($crate::orm::field_type::db_int::DBIntTrait::min_int(self))
        }
    };
    (@get_max_value) => {
        fn get_max_value(&self) -> $crate::php_serialize::PhpValue {
            $crate::php_serialize::PhpValue::str($crate::orm::field_type::db_int::DBIntTrait::max_int(self))
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_int::call(self, method, args)
        }
    };
    (@all) => {
        $crate::orm::field_type::db_int::db_int_forward!(set_value, require_field, get_field_spec, scaffold_form_field, null_value, prep_value_for_db, get_min_value, get_max_value, call);
    };
}
pub(crate) use db_int_forward;

impl DBFieldTrait for DBInt {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_INT
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_INT, DB_FIELD].contains(&class)
    }
    db_int_forward!(@all);
}

impl DBIntTrait for DBInt {}

