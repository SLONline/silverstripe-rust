//! `SilverStripe\ORM\FieldType\DBYear` – a `year(4)` column: MySQL's two digit shorthands expanded on set,
//! a dropdown of the years from now back to 1901.

use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::forms::dropdown_field::DropdownField;
use crate::forms::form_field::{rc, FieldRc};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::{Key, PhpValue};
use crate::view::Engine;

/// DBYear::class
pub const DB_YEAR: &str = "SilverStripe\\ORM\\FieldType\\DBYear";
/// DBYear::MIN_YEAR (MySQL year datatype supports years between 1901 and 2155)
pub const MIN_YEAR: i64 = 1901;
/// DBYear::MAX_YEAR
pub const MAX_YEAR: i64 = 2155;

/// `SilverStripe\ORM\FieldType\DBYear`: a year.
#[derive(Clone, Debug)]
pub struct DBYear {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBYear {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBYear {
        let mut f = DBYear { base: DBFieldBase::new(name) };
        f.init(options);
        f
    }

    /// getDefaultOptions($start = null, $end = null) (private): the years from `start` (this year) down to `end`
    fn get_default_options(&self, start: Option<i64>, end: Option<i64>) -> PhpValue {
        use chrono::Datelike;
        let start = start.filter(|s| *s != 0).unwrap_or_else(|| chrono::Local::now().year() as i64);
        let end = end.filter(|e| *e != 0).unwrap_or(MIN_YEAR);
        PhpValue::Array((end..=start).rev().map(|y| (Key::Int(y), PhpValue::Int(y))).collect())
    }
}

impl DBFieldTrait for DBYear {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_YEAR
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_YEAR, DB_FIELD].contains(&class)
    }

    /// requireField()
    fn require_field(&self, sm: &mut dyn DBSchemaManager) {
        let spec = self.get_field_spec(sm).unwrap();
        sm.require_field(&self.get_table().unwrap_or_default(), &self.get_name(), &spec);
    }

    /// getFieldSpec()
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(FieldSpec::Arr { ty: "year".into(), parts: Parts { datatype: "year".into(), precision: Some("4".into()), ..Default::default() }, generated: None })
    }

    /// scaffoldFormField(): a dropdown of the years
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(DropdownField::new(&self.get_name(), title, self.get_default_options(None, None), PhpValue::Null)))
    }

    /// setValue(): '0000' is 0, '00' 2000, string ints are ints, 1-69 → 20xx and 70-99 → 19xx
    fn set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) {
        let mut v = value;
        // 0 is used to represent a null value, which will be stored as 0000 in MySQL
        if v == PhpValue::str("0000") {
            v = PhpValue::Int(0);
        }
        // shorthand for 2000 in MySQL
        if v == PhpValue::str("00") {
            v = PhpValue::Int(2000);
        }
        // convert string int to int
        if let PhpValue::Str(s) = &v {
            if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                v = PhpValue::Int(PhpValue::Str(s.clone()).to_int());
            }
        }
        if let PhpValue::Int(i) = v {
            // shorthand for 2001-2069 in MySQL
            if (1..=69).contains(&i) {
                v = PhpValue::Int(2000 + i);
            }
            // shorthand for 1970-1999 in MySQL
            if (70..=99).contains(&i) {
                v = PhpValue::Int(1900 + i);
            }
        }
        self.base.value = v;
    }

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::Int(MIN_YEAR)
    }

    /// getMaxValue()
    fn get_max_value(&self) -> PhpValue {
        PhpValue::Int(MAX_YEAR)
    }
}
