//! DBDate::parseDate() / DBDatetime / DBTime::parseTime() – the setValue() normalisation of the date types
//! (timestamps and strtotime() in UTC, the PHP default timezone of the reference install).

use chrono::{DateTime, NaiveDateTime};

use crate::php_ops::strtotime;
use crate::php_serialize::PhpValue;

/// The date type parse_date() normalises a value as.
#[derive(Clone, Copy, PartialEq)]
pub enum DateKind {
    /// DBDate (y-MM-dd)
    Date,
    /// DBDatetime (y-MM-dd HH:mm:ss)
    Datetime,
    /// DBTime (HH:mm:ss)
    Time,
}

impl DateKind {
    fn format(self, d: &NaiveDateTime) -> String {
        match self {
            DateKind::Date => d.format("%Y-%m-%d").to_string(),
            DateKind::Datetime => d.format("%Y-%m-%d %H:%M:%S").to_string(),
            DateKind::Time => d.format("%H:%M:%S").to_string(),
        }
    }

    /// the InvalidArgumentException message of setValue()
    fn invalid(self, value: &str) -> String {
        match self {
            DateKind::Time => "InvalidArgumentException: Invalid date passed. Use HH:mm:ss to prevent this error.".into(),
            _ => format!("InvalidArgumentException: Invalid date: '{value}'. Use y-MM-dd to prevent this error."),
        }
    }
}

/// `$formatter->format($timestamp)` (int / float / numeric string, fraction truncated)
fn from_timestamp(value: &PhpValue) -> Option<NaiveDateTime> {
    let ts = value.to_float().trunc();
    if !ts.is_finite() || ts.abs() > 1e15 {
        return None;
    }
    DateTime::from_timestamp(ts as i64, 0).map(|d| d.naive_utc())
}

fn now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

/// DBDate::explodeDateString() + fixInputDate(): `Ok(None)` for an all-zero date
fn fix_input_date(value: &str, kind: DateKind) -> Result<Option<String>, String> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?s)^(\d+)[-/.](\d+)[-/.](\d+)(.*)$").unwrap());
    let c = re.captures(value).ok_or_else(|| kind.invalid(value))?;
    let num = |s: &str| s.parse::<f64>().unwrap_or(f64::INFINITY);
    let mut parts = [c[1].to_string(), c[2].to_string(), c[3].to_string()];
    // Flip d-m-y to y-m-d
    if num(&parts[0]) < 1000.0 && num(&parts[2]) > 1000.0 {
        parts.reverse();
    }
    if num(&parts[0]) < 1000.0 && num(&parts[0]) != 0.0 {
        return Err(kind.invalid(value));
    }
    let int = |s: &str| s.parse::<i64>().unwrap_or(i64::MAX);
    let (y, m, d) = (int(&parts[0]), int(&parts[1]), int(&parts[2]));
    if y == 0 && m == 0 && d == 0 {
        return Ok(None);
    }
    // checkdate()
    let valid = (1..=32767).contains(&y)
        && (1..=12).contains(&m)
        && d >= 1
        && chrono::NaiveDate::from_ymd_opt(y as i32, m as u32, d as u32).is_some();
    if !valid {
        return Err(kind.invalid(value));
    }
    Ok(Some(format!("{y}-{m:02}-{d:02}{}", &c[4])))
}

/// setValue() of DBDate / DBDatetime / DBTime: `Ok(None)` is an empty value, `Err` the exception it throws
pub fn parse_date(value: &PhpValue, kind: DateKind) -> Result<Option<String>, String> {
    // Skip empty values
    if value.is_empty() && !value.is_numeric() {
        return Ok(None);
    }
    let parsed = if value.is_array() {
        // a localtime() array: the strict date formatters refuse it, the time one reads the missing keys as 0
        match kind {
            DateKind::Time => Some(NaiveDateTime::default()),
            _ => None,
        }
    } else if value.is_numeric() {
        from_timestamp(value)
    } else {
        let s = value.to_php_string();
        match kind {
            DateKind::Time => strtotime(&s, now()),
            _ => match fix_input_date(&s, kind)? {
                None => return Ok(None),
                Some(fixed) => strtotime(&fixed, now()),
            },
        }
    };
    // `$formatter->format(false)` fails: the exception names the value as false (an empty string)
    parsed.map(|d| Some(kind.format(&d))).ok_or_else(|| kind.invalid(""))
}

// ---------------------------------------------------------------------------------------------
// SilverStripe\ORM\FieldType\DBDate – a date (`date` column) stored as y-MM-dd, formatted with
// IntlDateFormatter in the current locale. DBDatetime embeds it and takes its methods through
// [`DBDateTrait`].

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use crate::forms::date_field::DateField;
use crate::forms::form_field::{rc, FieldRc};
use crate::i18n::i18n::I18n;
use crate::intl_date_formatter::{self as idf, IntlDateFormatter};
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::view::Engine;

/// DBDate::class
pub const DB_DATE: &str = "SilverStripe\\ORM\\FieldType\\DBDate";
/// DBDate::ISO_DATE
pub const ISO_DATE: &str = "y-MM-dd";
/// DBDate::ISO_LOCALE
pub const ISO_LOCALE: &str = "en_US";

/// The formats Member::getDateFormat() / getTimeFormat() / getLocale() give FormatFromSettings()
/// (`Security::getCurrentUser()` is the caller's: None is no member)
#[derive(Clone, Debug)]
pub struct MemberFormats {
    /// Member::getDateFormat()
    pub date_format: String,
    /// Member::getTimeFormat()
    pub time_format: String,
    /// Member::getLocale()
    pub locale: String,
}

/// `SilverStripe\ORM\FieldType\DBDate`: a date (`date` column) stored as y-MM-dd.
#[derive(Clone, Debug)]
pub struct DBDate {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
}

impl DBDate {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBDate {
        let mut f = DBDate { base: DBFieldBase::new(name) };
        f.init(options);
        f
    }
}

/// a unix timestamp as the formatter's date (UTC)
pub fn timestamp_date(ts: i64) -> NaiveDateTime {
    DateTime::from_timestamp(ts, 0).map(|d| d.naive_utc()).unwrap_or_default()
}

/// `strtotime($s)` as a timestamp: None is false
pub fn strtotime_ts(s: &str) -> Option<i64> {
    strtotime(s, now()).map(|d| d.and_utc().timestamp())
}

/// DBDatetime::now()->getTimestamp()
pub fn now_timestamp() -> i64 {
    strtotime_ts(&crate::orm::db_now()).unwrap_or(0)
}

/// PHP `round()` of a float, as `(string)` injects it
fn round_str(f: f64) -> String {
    crate::view::field_type::php_float_to_string(f.round())
}

/// DBDate's own methods (DBDatetime overrides the formatter lengths and the ISO format)
pub trait DBDateTrait: DBFieldTrait {
    /// the setValue() normalisation kind (DBDate: y-MM-dd, DBDatetime: y-MM-dd HH:mm:ss)
    fn date_kind(&self) -> DateKind {
        DateKind::Date
    }

    /// the time length of getFormatter() (DBDate: NONE, DBDatetime: SHORT)
    fn formatter_time_length(&self) -> i64 {
        idf::NONE
    }

    /// the time length of getCustomFormatter() (DBDate: NONE, DBDatetime: MEDIUM)
    fn custom_formatter_time_length(&self) -> i64 {
        idf::NONE
    }

    /// getFormatter($dateLength = MEDIUM, $timeLength)
    fn get_formatter(&self, date_length: i64, time_length: i64) -> IntlDateFormatter {
        self.get_custom_formatter(None, None, date_length, time_length)
    }

    /// getCustomFormatter($locale = null, $pattern = null, $dateLength = MEDIUM, $timeLength)
    fn get_custom_formatter(&self, locale: Option<&str>, pattern: Option<&str>, date_length: i64, time_length: i64) -> IntlDateFormatter {
        let locale = locale.filter(|l| !l.is_empty() && *l != "0").map(String::from).unwrap_or_else(I18n::get_locale);
        let mut formatter = IntlDateFormatter::create(&locale, date_length, time_length);
        if let Some(p) = pattern.filter(|p| !p.is_empty() && *p != "0") {
            formatter.set_pattern(p);
        }
        formatter
    }

    /// getInternalFormatter()
    fn get_internal_formatter(&self) -> IntlDateFormatter {
        let mut formatter = self.get_custom_formatter(Some(ISO_LOCALE), Some(&self.get_iso_format()), idf::MEDIUM, self.custom_formatter_time_length());
        formatter.set_lenient(false);
        formatter
    }

    /// getISOFormat()
    fn get_iso_format(&self) -> String {
        ISO_DATE.into()
    }

    /// `!$this->value`
    fn has_value(&self) -> bool {
        self.get_value().truthy()
    }

    /// `$formatter->format($this->getTimestamp())`
    fn format_with(&self, formatter: &IntlDateFormatter) -> String {
        formatter.format(&timestamp_date(self.get_timestamp()))
    }

    /// Nice()
    fn nice(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::MEDIUM, self.formatter_time_length()))
    }

    /// Year()
    fn year(&self) -> String {
        self.format("y", None)
    }

    /// DayOfWeek()
    fn day_of_week(&self) -> String {
        self.format("cccc", None)
    }

    /// Month()
    fn month(&self) -> String {
        self.format("LLLL", None)
    }

    /// ShortMonth()
    fn short_month(&self) -> String {
        self.format("LLL", None)
    }

    /// DayOfMonth($includeOrdinal = false): NumberFormatter::ORDINAL of the current locale
    fn day_of_month(&self, include_ordinal: bool) -> String {
        let number = self.format("d", None);
        if include_ordinal && !number.is_empty() && number != "0" {
            let n = number.parse::<usize>().unwrap_or(0);
            let ld = crate::view::i18n::locale_data(&I18n::get_locale());
            return n.checked_sub(1).and_then(|i| ld.ordinals.get(i)).map(|s| s.to_string()).unwrap_or(number);
        }
        number
    }

    /// Short()
    fn short(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::SHORT, self.formatter_time_length()))
    }

    /// Long()
    fn long(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::LONG, self.formatter_time_length()))
    }

    /// Full()
    fn full(&self) -> String {
        if !self.has_value() {
            return String::new();
        }
        self.format_with(&self.get_formatter(idf::FULL, self.formatter_time_length()))
    }

    /// Format($format, $locale = null)
    fn format(&self, format: &str, locale: Option<&str>) -> String {
        if !self.has_value() {
            return String::new();
        }
        // Replace {o} with ordinal representation of day of the month
        let format = if format.contains("{o}") {
            format.replace("{o}", &format!("'{}'", self.day_of_month(true)))
        } else {
            format.to_string()
        };
        let formatter = self.get_custom_formatter(locale, Some(&format), idf::MEDIUM, self.custom_formatter_time_length());
        self.format_with(&formatter)
    }

    /// getTimestamp(): strtotime() of the value (false is 0)
    fn get_timestamp(&self) -> i64 {
        if self.has_value() {
            return strtotime_ts(&self.get_value().to_php_string()).unwrap_or(0);
        }
        0
    }

    /// FormatFromSettings($member = null): the member's formats, else Nice()
    fn format_from_settings(&self, member: Option<&MemberFormats>) -> String {
        match member {
            // Fall back to nice
            None => self.nice(),
            // Get user format
            Some(m) => self.format(&m.date_format, Some(&m.locale)),
        }
    }

    /// RangeString($otherDateObj, $includeOrdinals = false)
    fn range_string(&self, other: &dyn DBDateTrait, include_ordinals: bool) -> String {
        let (d1, d2) = (self.day_of_month(include_ordinals), other.day_of_month(include_ordinals));
        let (m1, m2) = (self.short_month(), other.short_month());
        let (y1, y2) = (self.year(), other.year());
        if !PhpValue::Str(y1.clone()).loose_eq(&PhpValue::Str(y2.clone())) {
            return format!("{d1} {m1} {y1} - {d2} {m2} {y2}");
        }
        if m1 != m2 {
            return format!("{d1} {m1} - {d2} {m2} {y1}");
        }
        format!("{d1} - {d2} {m1} {y1}")
    }

    /// Rfc822(): `date('r')`, null without a value
    fn rfc822(&self) -> Option<String> {
        if self.has_value() {
            return Some(timestamp_date(self.get_timestamp()).format("%a, %d %b %Y %H:%M:%S +0000").to_string());
        }
        None
    }

    /// Rfc2822()
    fn rfc2822(&self) -> String {
        let mut formatter = self.get_internal_formatter();
        formatter.set_pattern("y-MM-dd HH:mm:ss");
        self.format_with(&formatter)
    }

    /// Rfc3339(): `date('c')`
    fn rfc3339(&self) -> String {
        timestamp_date(self.get_timestamp()).format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
    }

    /// Ago($includeSeconds = true, $significance = 2): null without a value
    fn ago(&self, include_seconds: bool, significance: i64) -> Option<String> {
        if !self.has_value() {
            return None;
        }
        let difference = self.time_diff(include_seconds, significance).unwrap_or_default();
        Some(if self.get_timestamp() <= now_timestamp() {
            I18n::t(&format!("{DB_DATE}.TIMEDIFFAGO"), Some("{difference} ago"), &[("difference", difference)])
        } else {
            I18n::t(&format!("{DB_DATE}.TIMEDIFFIN"), Some("in {difference}"), &[("difference", difference)])
        })
    }

    /// TimeDiff($includeSeconds = true, $significance = 2): None is false
    fn time_diff(&self, include_seconds: bool, significance: i64) -> Option<String> {
        if !self.has_value() {
            return None;
        }
        let ago = (self.get_timestamp() - now_timestamp()).abs();
        if ago < 60 && !include_seconds {
            return Some(I18n::t(&format!("{DB_DATE}.LessThanMinuteAgo"), Some("less than a minute"), &[]));
        }
        let format = if ago < significance * 60 && include_seconds {
            "seconds"
        } else if ago < significance * 3600 {
            "minutes"
        } else if ago < significance * 86400 {
            "hours"
        } else if ago < significance * 86400 * 30 {
            "days"
        } else if ago < significance * 86400 * 365 {
            "months"
        } else {
            "years"
        };
        self.time_diff_in(format).ok().flatten()
    }

    /// TimeDiffIn($format): None is null; Err the InvalidArgumentException of an unknown format
    fn time_diff_in(&self, format: &str) -> Result<Option<String>, String> {
        if !self.has_value() {
            return Ok(None);
        }
        let ago = (self.get_timestamp() - now_timestamp()).abs();
        let a = ago as f64;
        let (key, default, span) = match format {
            "seconds" => ("SECONDS_SHORT_PLURALS", "{count} sec|{count} secs", ago.to_string()),
            "minutes" => ("MINUTES_SHORT_PLURALS", "{count} min|{count} mins", round_str(a / 60.0)),
            "hours" => ("HOURS_SHORT_PLURALS", "{count} hour|{count} hours", round_str(a / 3600.0)),
            "days" => ("DAYS_SHORT_PLURALS", "{count} day|{count} days", round_str(a / 86400.0)),
            "months" => ("MONTHS_SHORT_PLURALS", "{count} month|{count} months", round_str(a / 86400.0 / 30.0)),
            "years" => ("YEARS_SHORT_PLURALS", "{count} year|{count} years", round_str(a / 86400.0 / 365.0)),
            _ => return Err(format!("InvalidArgumentException: Invalid format {format}")),
        };
        Ok(Some(I18n::t(&format!("{DB_DATE}.{key}"), Some(default), &[("count", span)])))
    }

    /// InPast(): `strtotime($value) < now` (false compares as a bool)
    fn in_past(&self) -> bool {
        let now = now_timestamp();
        match strtotime_ts(&self.get_value().to_php_string()) {
            Some(t) => t < now,
            None => now != 0,
        }
    }

    /// InFuture()
    fn in_future(&self) -> bool {
        match strtotime_ts(&self.get_value().to_php_string()) {
            Some(t) => t > now_timestamp(),
            None => false,
        }
    }

    /// IsToday()
    fn is_today(&self) -> bool {
        self.format(ISO_DATE, None) == crate::orm::field_type::db_datetime::DBDatetime::now().format(ISO_DATE, None)
    }

    /// modify($adjustment): the value moved by a strtotime() adjustment
    fn modify(&mut self, adjustment: &str) -> Result<(), String> {
        let base = timestamp_date(self.get_timestamp());
        let modified = strtotime(adjustment, base).map(|d| PhpValue::Int(d.and_utc().timestamp())).unwrap_or(PhpValue::Bool(false));
        self.try_set_value(modified, None, true)
    }

    /// URLDate()
    fn url_date(&self) -> String {
        crate::view::dbfield::urlencode(&self.format(ISO_DATE, Some(ISO_LOCALE)), true)
    }
}

/// DBDate::setValue(): Err is the InvalidArgumentException
pub fn try_set_value<T: DBDateTrait + ?Sized>(this: &mut T, value: PhpValue) -> Result<(), String> {
    let value = parse_date(&value, this.date_kind())?;
    this.base_mut().value = value.map(PhpValue::Str).unwrap_or(PhpValue::Null);
    Ok(())
}

/// DBDate::getFieldSpec()
pub fn get_field_spec(datatype: &str) -> FieldSpec {
    FieldSpec::Arr { ty: datatype.into(), parts: Parts { datatype: datatype.into(), ..Default::default() }, generated: None }
}

/// DBDate's public methods by name (then DBField's)
pub fn call<T: DBDateTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    let bool_arg = |i: usize, d: bool| args.get(i).map(|v| v.truthy()).unwrap_or(d);
    let int = |i: usize, d: i64| args.get(i).map(|v| v.to_int()).unwrap_or(d);
    let str_arg = |i: usize| args.get(i).filter(|v| !v.is_null()).map(|v| v.to_php_string());
    let s = PhpValue::Str;
    let opt = |v: Option<String>| v.map(PhpValue::Str).unwrap_or(PhpValue::Null);
    Some(match method {
        "nice" => s(this.nice()),
        "year" => s(this.year()),
        "dayofweek" => s(this.day_of_week()),
        "month" => s(this.month()),
        "shortmonth" => s(this.short_month()),
        "dayofmonth" => s(this.day_of_month(bool_arg(0, false))),
        "short" => s(this.short()),
        "long" => s(this.long()),
        "full" => s(this.full()),
        "format" => s(this.format(&str_arg(0).unwrap_or_default(), str_arg(1).as_deref())),
        "getisoformat" => s(this.get_iso_format()),
        "gettimestamp" => PhpValue::Int(this.get_timestamp()),
        "formatfromsettings" => s(this.format_from_settings(None)),
        "rfc822" => opt(this.rfc822()),
        "rfc2822" => s(this.rfc2822()),
        "rfc3339" => s(this.rfc3339()),
        "ago" => opt(this.ago(bool_arg(0, true), int(1, 2))),
        "timediff" => this.time_diff(bool_arg(0, true), int(1, 2)).map(PhpValue::Str).unwrap_or(PhpValue::Bool(false)),
        "timediffin" => match this.time_diff_in(&str_arg(0).unwrap_or_default()) {
            Ok(v) => opt(v),
            Err(e) => panic!("{e}"),
        },
        "inpast" => PhpValue::Bool(this.in_past()),
        "infuture" => PhpValue::Bool(this.in_future()),
        "istoday" => PhpValue::Bool(this.is_today()),
        "urldate" => s(this.url_date()),
        _ => return super::db_field::parent::call(this, method, args),
    })
}

/// DBDate's overrides of DBField methods, for DBDatetime
macro_rules! db_date_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_date::db_date_forward!(@ $m); )* };
    (@set_value) => {
        fn set_value(&mut self, value: $crate::php_serialize::PhpValue, _record: Option<$crate::orm::field_type::db_field::Record>, _mark_changed: bool) {
            if let Err(e) = $crate::orm::field_type::db_date::try_set_value(self, value) {
                panic!("{e}");
            }
        }
    };
    (@try_set_value) => {
        fn try_set_value(&mut self, value: $crate::php_serialize::PhpValue, _record: Option<$crate::orm::field_type::db_field::Record>, _mark_changed: bool) -> Result<(), String> {
            $crate::orm::field_type::db_date::try_set_value(self, value)
        }
    };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            let spec = self.get_field_spec(sm).expect("getFieldSpec()");
            sm.require_field(&self.get_table().unwrap_or_default(), &self.get_name(), &spec);
        }
    };
}
pub(crate) use db_date_forward;

impl DBFieldTrait for DBDate {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_DATE
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_DATE, DB_FIELD].contains(&class)
    }
    db_date_forward!(set_value, try_set_value, require_field);

    /// getFieldSpec()
    fn get_field_spec(&self, _sm: &mut dyn DBSchemaManager) -> Option<FieldSpec> {
        Some(get_field_spec("date"))
    }

    /// scaffoldFormField(): an HTML5 DateField
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        let mut field = DateField::new(&self.get_name(), title, PhpValue::Null);
        field.html5 = true;
        Some(rc(field))
    }

    /// getMinValue()
    fn get_min_value(&self) -> PhpValue {
        PhpValue::str("0000-00-00")
    }

    /// getMaxValue()
    fn get_max_value(&self) -> PhpValue {
        PhpValue::str("9999-12-31")
    }

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        call(self, method, args)
    }
}

impl DBDateTrait for DBDate {}
