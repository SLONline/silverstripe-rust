//! `SilverStripe\ORM\FieldType\DBBigInt` – a 64 bit integer (`bigint(8)` column), validated by the
//! BigIntFieldValidator instead of the IntFieldValidator (`field_validators` config).

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_int::{self, db_int_forward, DBInt, DBIntTrait, DB_INT};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};

/// DBBigInt::class
pub const DB_BIG_INT: &str = "SilverStripe\\ORM\\FieldType\\DBBigInt";

/// `SilverStripe\ORM\FieldType\DBBigInt`: a 64 bit integer.
#[derive(Clone, Debug)]
pub struct DBBigInt {
    /// The DBInt properties (the PHP parent class).
    pub int: DBInt,
}

impl DBBigInt {
    /// __construct() (DBInt's)
    pub fn new(name: Option<&str>, default_val: i64) -> DBBigInt {
        let mut f = DBBigInt { int: DBInt::alloc(name, default_val) };
        f.init(vec![]);
        f
    }
}

impl DBFieldTrait for DBBigInt {
    fn base(&self) -> &DBFieldBase {
        &self.int.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.int.base
    }
    fn class(&self) -> &'static str {
        DB_BIG_INT
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_BIG_INT, DB_INT, DB_FIELD].contains(&class)
    }
    db_int_forward!(set_value, require_field, scaffold_form_field, null_value, prep_value_for_db, get_min_value, get_max_value, call);

    /// getFieldSpec(): DBInt's as a `bigint(8)`
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        let mut spec = db_int::get_field_spec(self);
        if let FieldSpec::Arr { ty, parts, .. } = &mut spec {
            *ty = "bigint".into();
            parts.datatype = "bigint".into();
            parts.precision = Some("8".into());
        }
        Some(spec)
    }
}

impl DBIntTrait for DBBigInt {
    fn min_int(&self) -> &'static str {
        "-9223372036854775808"
    }
    fn max_int(&self) -> &'static str {
        "9223372036854775807"
    }
}
