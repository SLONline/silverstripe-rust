//! `SilverStripe\ORM\FieldType\DBDouble` – a DBFloat stored as a `double` column (MySQL).

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_float::{db_float_forward, DBFloat, DBFloatTrait, DB_FLOAT};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};

/// DBDouble::class
pub const DB_DOUBLE: &str = "SilverStripe\\ORM\\FieldType\\DBDouble";

/// `SilverStripe\ORM\FieldType\DBDouble`: a double precision floating point number.
#[derive(Clone, Debug)]
pub struct DBDouble {
    /// The DBFloat properties (the PHP parent class).
    pub float: DBFloat,
}

impl DBDouble {
    /// __construct() (DBFloat's)
    pub fn new(name: Option<&str>, default_val: f64) -> DBDouble {
        let mut f = DBDouble { float: DBFloat::alloc(name, default_val) };
        f.init(vec![]);
        f
    }
}

impl DBFieldTrait for DBDouble {
    fn base(&self) -> &DBFieldBase {
        &self.float.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.float.base
    }
    fn class(&self) -> &'static str {
        DB_DOUBLE
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_DOUBLE, DB_FLOAT, DB_FIELD].contains(&class)
    }
    db_float_forward!(set_value, require_field, scaffold_form_field, null_value, prep_value_for_db, get_min_value, get_max_value, call);

    /// getFieldSpec(): `double` on MySQL (the only connector here)
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(FieldSpec::Str("double".into()))
    }
}

impl DBFloatTrait for DBDouble {}
