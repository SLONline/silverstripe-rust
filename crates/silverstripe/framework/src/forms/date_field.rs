//! `SilverStripe\Forms\DateField` – a date input. HTML5 mode (the default) uses ISO 8601 `y-MM-dd` both ways;
//! with setHTML5(false) the value is shown in the locale's IntlDateFormatter pattern (parsing localised input
//! is not ported yet – only ISO input is accepted).

use chrono::NaiveDate;

use super::date_field_disabled::DateFieldDisabled;
use super::form_field::{self, FieldRc, FormFieldTrait};
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::i18n::locale_data;

/// PHP class name `SilverStripe\Forms\DateField`.
pub const DATE_FIELD: &str = "SilverStripe\\Forms\\DateField";
const ANCESTRY: &[&str] = &[DATE_FIELD, TEXT_FIELD, form_field::FORM_FIELD];
/// DBDate::ISO_LOCALE
pub const ISO_LOCALE: &str = "en_US";

/// `DateField`: a date input.
#[derive(Clone)]
pub struct DateField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    /// `$locale`: overrides the current locale (None: current locale).
    pub locale: Option<String>,
    /// `$dateFormat`: overrides the locale's date format (None: the locale's).
    pub date_format: Option<String>,
    /// IntlDateFormatter style (0 FULL … 3 SHORT)
    pub date_length: Option<usize>,
    /// `$minDate`: the earliest allowed date (ISO).
    pub min_date: Option<String>,
    /// `$maxDate`: the latest allowed date (ISO).
    pub max_date: Option<String>,
    /// `$html5`: use the HTML5 date input with ISO 8601 dates (default true).
    pub html5: bool,
    /// i18n::get_locale()
    pub current_locale: String,
}

impl DateField {
    /// `DateField::__construct($name, $title = null, $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> DateField {
        let mut text_field = TextField::parent(name, title, None);
        text_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_DATE.into());
        text_field.form_field.input_type = "date".into();
        let mut f = DateField {
            text_field,
            locale: None,
            date_format: None,
            date_length: None,
            min_date: None,
            max_date: None,
            html5: true,
            current_locale: ISO_LOCALE.into(),
        };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// DateField::getLocale()
    pub fn get_locale(&self) -> String {
        if self.html5 {
            return ISO_LOCALE.into();
        }
        self.locale.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| self.current_locale.clone())
    }

    /// DateField::getDateFormat()
    pub fn get_date_format(&self) -> String {
        if self.html5 {
            return "y-MM-dd".into();
        }
        if let Some(f) = &self.date_format {
            return f.clone();
        }
        locale_data(&self.get_locale()).date[self.date_length.unwrap_or(2)].to_string()
    }

    /// DateField::setMinDate()
    pub fn set_min_date(&mut self, d: &str) {
        self.min_date = tidy_internal(&PhpValue::str(d), true).and_then(|v| v.as_str().map(str::to_string));
    }

    /// DateField::setMaxDate()
    pub fn set_max_date(&mut self, d: &str) {
        self.max_date = tidy_internal(&PhpValue::str(d), true).and_then(|v| v.as_str().map(str::to_string));
    }

    /// DateField::internalToFrontend()
    pub fn internal_to_frontend_value(&self, value: &PhpValue) -> Option<String> {
        let date = tidy_internal(value, true)?;
        let d = parse_iso(date.as_str()?)?;
        let out = crate::view::dbfield::icu_format_with(&d.and_hms_opt(0, 0, 0)?, &self.get_date_format(), locale_data(&self.get_locale()));
        Some(out).filter(|s| !s.is_empty())
    }

    /// DateField::frontendToInternal(): the frontend formatter's (lenient) parse, formatted `y-MM-dd`
    pub fn frontend_to_internal(&self, date: &str) -> Option<String> {
        if date.is_empty() || date == "0" {
            return None;
        }
        if self.html5 {
            return icu_parse_iso(date, true).map(|d| d.format("%Y-%m-%d").to_string());
        }
        // getFrontendFormatter(): the locale's style (getDateLength(), MEDIUM by default) or setDateFormat()
        let length = self.date_length.map_or(crate::intl_date_formatter::MEDIUM, |l| l as i64);
        let mut from = crate::intl_date_formatter::IntlDateFormatter::create(&self.get_locale(), length, crate::intl_date_formatter::NONE);
        if let Some(f) = &self.date_format {
            from.set_pattern(f);
        }
        let timestamp = from.parse(date)?;
        Some(format_iso_date(&timestamp.date()))
    }
}

/// IntlDateFormatter::parse() with the ISO pattern `y-MM-dd`, not lenient (the internal formatter)
fn parse_iso(s: &str) -> Option<NaiveDate> {
    icu_parse_iso(s, false)
}

/// IntlDateFormatter::parse() with the pattern `y-MM-dd`: digits of any length, trailing text ignored, a two digit
/// year in the window of 80 years back / 20 forward; lenient = month and day overflow into the next ones
pub fn icu_parse_iso(s: &str, lenient: bool) -> Option<NaiveDate> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^(\d+)-(\d+)-(\d+)").unwrap());
    let c = re.captures(s)?;
    let mut year: i32 = c[1].parse().ok()?;
    if c[1].len() == 2 {
        use chrono::Datelike;
        let now = chrono::Local::now().year();
        let start = now - 80;
        year += start - start.rem_euclid(100);
        if year < start {
            year += 100;
        }
    }
    let month: i64 = c[2].parse().ok()?;
    let day: i64 = c[3].parse().ok()?;
    if !lenient {
        return NaiveDate::from_ymd_opt(year, u32::try_from(month).ok()?, u32::try_from(day).ok()?);
    }
    let months = i64::from(year) * 12 + month - 1;
    let first = NaiveDate::from_ymd_opt(i32::try_from(months.div_euclid(12)).ok()?, (months.rem_euclid(12) + 1) as u32, 1)?;
    first.checked_add_signed(chrono::Duration::days(day - 1))
}

/// IntlDateFormatter::format() with `y-MM-dd`: the year is not padded
pub fn format_iso_date(d: &NaiveDate) -> String {
    use chrono::Datelike;
    format!("{}-{:02}-{:02}", d.year(), d.month(), d.day())
}

/// `strtotime()` for the date formats stored by SilverStripe (`Y-m-d`, `Y-m-d H:i:s`, `Y/m/d`)
fn strtotime(s: &str) -> Option<NaiveDate> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^\s*(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T]\d{1,2}:\d{2}(?::\d{2})?)?\s*$").unwrap());
    let c = re.captures(s)?;
    NaiveDate::from_ymd_opt(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?)
}

/// DateField::tidyInternal(): `None` = null
pub fn tidy_internal(date: &PhpValue, return_null_on_failure: bool) -> Option<PhpValue> {
    if date.is_null() {
        return None;
    }
    let s = date.to_php_string();
    match parse_iso(&s).or_else(|| strtotime(&s)) {
        Some(d) => Some(PhpValue::Str(d.format("%Y-%m-%d").to_string())),
        None if return_null_on_failure => None,
        None => Some(date.clone()),
    }
}

/// i18n::convert_rfc1766()
pub fn convert_rfc1766(locale: &str) -> String {
    locale.replace('_', "-")
}

impl FormFieldTrait for DateField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        set_submitted_value(self, value)
    }
    fn set_value(&mut self, value: PhpValue) {
        self.text_field.form_field.value = tidy_internal(&value, false).unwrap_or(PhpValue::Null);
    }
    fn get_formatted_value(&self) -> PhpValue {
        self.internal_to_frontend_value(&self.text_field.form_field.value).into()
    }
    fn get_value_for_validation(&self) -> PhpValue {
        get_value_for_validation(self, self)
    }
    fn type_(&self) -> Option<String> {
        Some(type_())
    }
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self, self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self, self)
    }
    fn get_schema_validation(&self) -> PhpValue {
        get_schema_validation(self, self)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        validator_arg(self, method)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self, self)
    }
    /// FormField::performDisabledTransformation(): DateField_Disabled exists
    fn perform_disabled_transformation(&self) -> FieldRc {
        let clone = form_field::casted_copy(self, form_field::rc(DateFieldDisabled::new(&self.text_field.form_field.name)));
        clone.borrow_mut().set_disabled(true);
        clone
    }
}

/// DateField::setSubmittedValue()
pub fn set_submitted_value(df: &mut DateField, value: PhpValue) {
    if !value.truthy() {
        df.text_field.form_field.value = PhpValue::Null;
        return;
    }
    df.text_field.form_field.value = df.frontend_to_internal(&value.to_php_string()).into();
}

/// DateField::getValueForValidation()
pub fn get_value_for_validation(this: &dyn FormFieldTrait, df: &DateField) -> PhpValue {
    if this.get_value() == PhpValue::str("") { PhpValue::Null } else { df.text_field.form_field.value.clone() }
}

/// DateField::Type()
pub fn type_() -> String {
    "date text".into()
}

/// DateField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait, df: &DateField) -> PhpValue {
    let mut attributes = text_field::get_attributes(this, &df.text_field);
    attributes.set("lang", PhpValue::Str(convert_rfc1766(&df.get_locale())));
    if df.html5 {
        attributes.set("min", df.min_date.clone().into());
        attributes.set("max", df.max_date.clone().into());
    } else {
        attributes.set("type", PhpValue::str("text"));
    }
    attributes
}

/// DateField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, df: &DateField) -> PhpValue {
    let defaults = text_field::get_schema_data_defaults(this, &df.text_field);
    let data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr).merge(&PhpValue::assoc(vec![
        ("html5", PhpValue::Bool(df.html5)),
        ("min", df.min_date.clone().into()),
        ("max", df.max_date.clone().into()),
    ]));
    defaults.merge(&PhpValue::assoc(vec![("lang", PhpValue::Str(convert_rfc1766(&df.get_locale()))), ("data", data)]))
}

/// DateField::getSchemaValidation()
pub fn get_schema_validation(this: &dyn FormFieldTrait, df: &DateField) -> PhpValue {
    let mut rules = text_field::get_schema_validation(this, &df.text_field);
    rules.set("date", PhpValue::Bool(true));
    rules
}


/// DateField::performReadonlyTransformation(): a DateField_Disabled copy with the data value and locale
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait, df: &DateField) -> FieldRc {
    let field = form_field::casted_copy(this, form_field::rc(DateFieldDisabled::new(&df.text_field.form_field.name)));
    {
        let mut f = field.borrow_mut();
        f.set_value(this.data_value());
        if let Some(d) = f.downcast_mut::<DateFieldDisabled>() {
            d.date_field.locale = Some(df.get_locale());
        }
        f.set_readonly(true);
    }
    field
}

impl crate::forms::field_validator_converter::FieldValidatorConverterInterface for DateField {
    fn internal_to_frontend(&self, value: &PhpValue) -> Option<String> {
        self.internal_to_frontend_value(value)
    }
}

/// The arg calls of DateField's `$field_validators`: TextField's, getMinDate(), getMaxDate() and
/// getFieldValidatorConverter()
pub fn validator_arg(df: &DateField, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
    let opt = |v: &Option<String>| crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(v.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null));
    match method {
        "getmindate" => Some(opt(&df.min_date)),
        "getmaxdate" => Some(opt(&df.max_date)),
        "getfieldvalidatorconverter" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Converter(crate::forms::field_validator_converter::FieldValidatorConverterInterface::get_field_validator_converter(df))),
        _ => text_field::validator_arg(&df.text_field, method),
    }
}
