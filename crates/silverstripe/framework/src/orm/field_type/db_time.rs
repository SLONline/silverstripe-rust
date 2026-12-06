//! `SilverStripe\ORM\FieldType\DBTime` – a time of day (`time` column) stored as HH:mm:ss, formatted
//! with IntlDateFormatter in the current locale.

use super::db_date::{self, parse_date, DateKind, MemberFormats};
use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::time_field::TimeField;
use crate::i18n::i18n::I18n;
use crate::intl_date_formatter::{self as idf, IntlDateFormatter};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBTime::class
pub const DB_TIME: &str = "SilverStripe\\ORM\\FieldType\\DBTime";
/// DBTime::ISO_TIME
pub const ISO_TIME: &str = "HH:mm:ss";

/// `SilverStripe\ORM\FieldType\DBTime`: a time of day.
#[derive(Clone, Debug)]
pub struct DBTime {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBTime {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBTime {
        let mut f = DBTime { base: DBFieldBase::new(name) };
        f.init(options);
        f
    }

    /// getFormatter($timeLength = MEDIUM)
    pub fn get_formatter(&self, time_length: i64) -> IntlDateFormatter {
        IntlDateFormatter::create(&I18n::get_locale(), idf::NONE, time_length)
    }

    fn has_value(&self) -> bool {
        self.get_value().truthy()
    }

    fn format_with(&self, formatter: &IntlDateFormatter) -> String {
        formatter.format(&db_date::timestamp_date(self.get_timestamp()))
    }

    /// Short()
    pub fn short(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::SHORT))
    }

    /// Nice()
    pub fn nice(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::MEDIUM))
    }

    /// Format($format)
    pub fn format(&self, format: &str) -> String {
        if !self.has_value() {
            return String::new();
        }
        let mut formatter = self.get_formatter(idf::MEDIUM);
        formatter.set_pattern(format);
        self.format_with(&formatter)
    }

    /// FormatFromSettings($member = null): the member's time format, else Nice()
    pub fn format_from_settings(&self, member: Option<&MemberFormats>) -> String {
        match member {
            // Fall back to nice
            None => self.nice(),
            Some(m) => self.format(&m.time_format),
        }
    }

    /// getISOFormat()
    pub fn get_iso_format(&self) -> String {
        ISO_TIME.into()
    }

    /// getTimestamp(): strtotime() of the value (today at that time; false is 0)
    pub fn get_timestamp(&self) -> i64 {
        if self.has_value() {
            return db_date::strtotime_ts(&self.get_value().to_php_string()).unwrap_or(0);
        }
        0
    }
}

impl DBFieldTrait for DBTime {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_TIME
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_TIME, DB_FIELD].contains(&class)
    }

    /// setValue(): parseTime(); Err is the InvalidArgumentException
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, mark_changed: bool) {
        if let Err(e) = self.try_set_value(value, record, mark_changed) {
            panic!("{e}");
        }
    }

    fn try_set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) -> Result<(), String> {
        let value = parse_date(&value, DateKind::Time)?;
        self.base.value = value.map(PhpValue::Str).unwrap_or(PhpValue::Null);
        Ok(())
    }

    /// requireField()
    fn require_field(&self, sm: &mut dyn DBSchemaManager) {
        let spec = db_date::get_field_spec("time");
        sm.require_field(&self.get_table().unwrap_or_default(), &self.get_name(), &spec);
    }

    /// getFieldSpec()
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(db_date::get_field_spec("time"))
    }

    /// scaffoldFormField(): a TimeField
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(TimeField::new(&self.get_name(), title, PhpValue::Null)))
    }

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::str("00:00:00")
    }

    /// getMaxValue()
    fn get_max_value(&self) -> PhpValue {
        PhpValue::str("23:59:59")
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        let s = PhpValue::Str;
        Some(match method {
            "short" => s(self.short()),
            "nice" => s(self.nice()),
            "format" => s(self.format(&args.first().map(|v| v.to_php_string()).unwrap_or_default())),
            "formatfromsettings" => s(self.format_from_settings(None)),
            "getisoformat" => s(self.get_iso_format()),
            "gettimestamp" => PhpValue::Int(self.get_timestamp()),
            _ => return super::db_field::parent::call(self, method, args),
        })
    }
}
