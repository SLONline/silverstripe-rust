//! `SilverStripe\ORM\FieldType\DBDatetime` – a date and time (`datetime` column) stored as
//! y-MM-dd HH:mm:ss: DBDate with time formats, the mockable now() (its mock value lives in
//! [`crate::orm::db_now`]) and getTimeBetween().

use super::db_date::{self, db_date_forward, DBDate, DBDateTrait, DateKind, MemberFormats, ISO_LOCALE, DB_DATE};
use super::db_field::{DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::forms::datetime_field::DatetimeField;
use crate::forms::form_field::{rc, FieldRc};
use crate::i18n::i18n::I18n;
use crate::intl_date_formatter as idf;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec};
use crate::php_serialize::PhpValue;
use crate::view::Engine;
use chrono::{Datelike, NaiveDateTime};

/// DBDatetime::class
pub const DB_DATETIME: &str = "SilverStripe\\ORM\\FieldType\\DBDatetime";
/// DBDatetime::ISO_DATETIME
pub const ISO_DATETIME: &str = "y-MM-dd HH:mm:ss";
/// DBDatetime::ISO_DATETIME_NORMALISED
pub const ISO_DATETIME_NORMALISED: &str = "y-MM-dd'T'HH:mm:ss";

/// `SilverStripe\ORM\FieldType\DBDatetime`: a date and time.
#[derive(Clone, Debug)]
pub struct DBDatetime {
    /// The DBDate properties (the PHP parent class).
    pub date: DBDate,
    /// protected bool $immutable
    pub immutable: bool,
}

impl DBDatetime {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBDatetime {
        let mut f = DBDatetime { date: DBDate { base: DBFieldBase::new(name) }, immutable: false };
        f.init(options);
        f
    }

    /// setImmutable()
    pub fn set_immutable(&mut self, immutable: bool) {
        self.immutable = immutable;
    }

    /// setValue() of an immutable field: a new field instance with the value (this one is unchanged)
    pub fn with_value(&self, value: PhpValue) -> Result<DBDatetime, String> {
        let mut field = self.clone();
        field.immutable = false;
        db_date::try_set_value(&mut field, value)?;
        field.immutable = self.immutable;
        Ok(field)
    }

    /// DBDatetime::now(): the mock now (set_mock_now()) or time(), as a Datetime field
    pub fn now() -> DBDatetime {
        let mut now = DBDatetime::new(None, vec![]);
        let _ = db_date::try_set_value(&mut now, PhpValue::Str(crate::orm::db_now()));
        now
    }

    /// set_mock_now($datetime)
    pub fn set_mock_now(datetime: &str) -> Result<(), String> {
        let mut f = DBDatetime::new(None, vec![]);
        f.try_set_value(PhpValue::str(datetime), None, true)?;
        crate::orm::set_mock_now(&f.get_value().to_php_string());
        Ok(())
    }

    /// clear_mock_now()
    pub fn clear_mock_now() {
        crate::orm::clear_mock_now();
    }

    /// withFixedNow($time, $callback)
    pub fn with_fixed_now<R>(time: &str, callback: impl FnOnce() -> R) -> R {
        crate::orm::with_fixed_now(time, callback)
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> Vec<(&'static str, &'static str, &'static str)> {
        vec![("Now", "now", "Datetime")]
    }

    /// getTimeBetween($from, $to): the DateTime::diff() parts as words
    pub fn get_time_between(from: &dyn DBDateTrait, to: &dyn DBDateTrait) -> String {
        let a = db_date::timestamp_date(from.get_timestamp());
        let b = db_date::timestamp_date(to.get_timestamp());
        let (y, m, d, h, i, s) = date_diff(a, b);
        let t = |key: &str, default: &str, count: i64| I18n::t(&format!("{DB_DATETIME}.{key}"), Some(default), &[("count", count.to_string())]);
        let mut result = vec![];
        if y != 0 {
            result.push(t("nYears", "one year|{count} years", y));
        }
        if m != 0 {
            result.push(t("nMonths", "one month|{count} months", m));
        }
        if d != 0 {
            result.push(t("nDays", "one day|{count} days", d));
        }
        if h != 0 {
            result.push(t("nHours", "one hour|{count} hours", h));
        }
        if i != 0 {
            result.push(t("nMinutes", "one minute|{count} minutes", i));
        }
        let message = t("nSeconds", "one second|{count} seconds", s);
        if s != 0 {
            result.push(message.clone());
        }
        if result.is_empty() {
            return message;
        }
        result.join(", ")
    }

    /// Date()
    pub fn date(&self) -> String {
        self.format_with(&self.get_formatter(idf::MEDIUM, idf::NONE))
    }

    /// Time()
    pub fn time(&self) -> String {
        self.format_with(&self.get_formatter(idf::NONE, idf::MEDIUM))
    }

    /// Time12()
    pub fn time12(&self) -> String {
        self.format("h:mm a", None)
    }

    /// Time24()
    pub fn time24(&self) -> String {
        self.format("H:mm", None)
    }

    /// URLDatetime()
    pub fn url_datetime(&self) -> String {
        crate::view::dbfield::urlencode(&self.format(ISO_DATETIME, Some(ISO_LOCALE)), true)
    }
}

/// `$date->modify("+$months months")`: the day overflows into the next month like PHP's
fn add_months(d: NaiveDateTime, months: i64) -> NaiveDateTime {
    let total = d.year() as i64 * 12 + d.month0() as i64 + months;
    let (y, m0) = (total.div_euclid(12) as i32, total.rem_euclid(12) as u32);
    let first = chrono::NaiveDate::from_ymd_opt(y, m0 + 1, 1).unwrap_or_default();
    (first + chrono::Duration::days(d.day() as i64 - 1)).and_time(d.time())
}

/// DateTime::diff(): years, months, days, hours, minutes, seconds between two times (UTC): the
/// whole months from the earlier time that do not pass the later one, then the rest
fn date_diff(a: NaiveDateTime, b: NaiveDateTime) -> (i64, i64, i64, i64, i64, i64) {
    let (from, to) = if a <= b { (a, b) } else { (b, a) };
    let mut months = (to.year() as i64 - from.year() as i64) * 12 + to.month() as i64 - from.month() as i64;
    while months > 0 && add_months(from, months) > to {
        months -= 1;
    }
    let rest = (to - add_months(from, months)).num_seconds();
    (months / 12, months % 12, rest / 86400, rest % 86400 / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::date_diff;

    #[test]
    fn diff_like_php() {
        // expected values from PHP DateTime::diff() (UTC)
        let p = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap();
        let cases = [
            ("2024-01-31 10:00:00", "2024-03-01 09:00:00", (0, 0, 29, 23, 0, 0)),
            ("2023-05-15 23:59:59", "2024-05-15 00:00:00", (0, 11, 29, 0, 0, 1)),
            ("2024-03-31 00:00:00", "2024-02-29 12:30:15", (0, 1, 1, 11, 29, 45)),
            ("2020-02-29 00:00:00", "2021-02-28 00:00:00", (0, 11, 30, 0, 0, 0)),
            ("2024-01-10 05:06:07", "2024-01-10 05:06:07", (0, 0, 0, 0, 0, 0)),
            ("2023-12-31 22:00:00", "2024-01-01 01:00:01", (0, 0, 0, 3, 0, 1)),
        ];
        for (a, b, e) in cases {
            assert_eq!(date_diff(p(a), p(b)), e, "{a} {b}");
        }
    }
}

impl DBFieldTrait for DBDatetime {
    fn base(&self) -> &DBFieldBase {
        &self.date.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.date.base
    }
    fn class(&self) -> &'static str {
        DB_DATETIME
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_DATETIME, DB_DATE, DB_FIELD].contains(&class)
    }
    db_date_forward!(require_field);

    /// setValue(): an immutable field keeps its value (PHP returns a changed clone, see [`DBDatetime::with_value`])
    fn set_value(&mut self, value: PhpValue, record: Option<Record>, mark_changed: bool) {
        if let Err(e) = self.try_set_value(value, record, mark_changed) {
            panic!("{e}");
        }
    }

    fn try_set_value(&mut self, value: PhpValue, _record: Option<Record>, _mark_changed: bool) -> Result<(), String> {
        if self.immutable {
            return self.with_value(value).map(|_| ());
        }
        db_date::try_set_value(self, value)
    }

    /// getFieldSpec(): DBDate's as a datetime
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(db_date::get_field_spec("datetime"))
    }

    /// scaffoldFormField(): a DatetimeField with the format as its placeholder (and an example
    /// description without HTML5)
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        let mut field = DatetimeField::new(&self.get_name(), title, PhpValue::Null);
        let date_time_format = field.get_datetime_format();
        let locale = field.get_locale();
        field.text_field.form_field.set_attribute("placeholder", PhpValue::Str(date_time_format.clone()));
        if !field.html5 {
            let date = DBDatetime::now().format(&date_time_format, Some(&locale));
            field.text_field.form_field.description =
                Some(I18n::t("SilverStripe\\Forms\\FormField.EXAMPLE", Some("e.g. {format}"), &[("format", date)]));
        }
        Some(rc(field))
    }

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::str("0000-00-00 00:00:00")
    }

    /// getMaxValue()
    fn get_max_value(&self) -> PhpValue {
        PhpValue::str("9999-12-31 23:59:59")
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        let s = PhpValue::Str;
        Some(match method {
            "date" => s(self.date()),
            "time" => s(self.time()),
            "time12" => s(self.time12()),
            "time24" => s(self.time24()),
            "urldatetime" => s(self.url_datetime()),
            "setimmutable" => return None,
            _ => return db_date::call(self, method, args),
        })
    }
}

impl DBDateTrait for DBDatetime {
    fn date_kind(&self) -> DateKind {
        DateKind::Datetime
    }
    fn formatter_time_length(&self) -> i64 {
        idf::SHORT
    }
    fn custom_formatter_time_length(&self) -> i64 {
        idf::MEDIUM
    }
    fn get_iso_format(&self) -> String {
        ISO_DATETIME.into()
    }

    /// FormatFromSettings(): the member's date and time formats
    fn format_from_settings(&self, member: Option<&MemberFormats>) -> String {
        match member {
            None => self.nice(),
            Some(m) => self.format(&format!("{} {}", m.date_format, m.time_format), Some(&m.locale)),
        }
    }
}
