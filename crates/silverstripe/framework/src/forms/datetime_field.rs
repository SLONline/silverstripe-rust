//! `SilverStripe\Forms\DatetimeField` – a date and time input. HTML5 mode (the default) uses the normalised ISO
//! 8601 `y-MM-dd'T'HH:mm:ss`; with setHTML5(false) the locale's IntlDateFormatter date/time pattern.

use super::date_field::{convert_rfc1766, ISO_LOCALE};
use super::form_field::{self, FormFieldTrait, FieldRc};
use super::text_field::{self, TextField, TEXT_FIELD};
use super::time_field::now;
use crate::intl_date_formatter::{self as intl, IntlDateFormatter};
use crate::php_ops::strtotime;
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\DatetimeField`.
pub const DATETIME_FIELD: &str = "SilverStripe\\Forms\\DatetimeField";
const ANCESTRY: &[&str] = &[DATETIME_FIELD, TEXT_FIELD, form_field::FORM_FIELD];
/// DBDatetime::ISO_DATETIME
pub const ISO_DATETIME: &str = "y-MM-dd HH:mm:ss";
/// DBDatetime::ISO_DATETIME_NORMALISED
pub const ISO_DATETIME_NORMALISED: &str = "y-MM-dd'T'HH:mm:ss";

/// `DatetimeField`: a date and time input.
#[derive(Clone)]
pub struct DatetimeField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    /// `$html5`: use the HTML5 `datetime-local` input with ISO 8601 values (default true).
    pub html5: bool,
    /// `$locale`: overrides the current locale (None: current locale).
    pub locale: Option<String>,
    /// `$minDatetime`: the earliest allowed date and time.
    pub min_datetime: Option<String>,
    /// `$maxDatetime`: the latest allowed date and time.
    pub max_datetime: Option<String>,
    /// `$datetimeFormat`: overrides the locale's date/time format (None: the locale's).
    pub datetime_format: Option<String>,
    /// `$dateLength`: IntlDateFormatter style of the date part (FULL, SHORT …).
    pub date_length: Option<i64>,
    /// `$timeLength`: IntlDateFormatter style of the time part (FULL, SHORT …).
    pub time_length: Option<i64>,
    /// `$timezone`: custom timezone of the value.
    pub timezone: Option<String>,
    /// i18n::get_locale()
    pub current_locale: String,
}

impl DatetimeField {
    /// `DatetimeField::__construct($name, $title = null, $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> DatetimeField {
        let mut text_field = TextField::parent(name, title, None);
        text_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_DATETIME.into());
        text_field.form_field.input_type = "datetime-local".into();
        let mut f = DatetimeField {
            text_field,
            html5: true,
            locale: None,
            min_datetime: None,
            max_datetime: None,
            datetime_format: None,
            date_length: None,
            time_length: None,
            timezone: None,
            current_locale: ISO_LOCALE.into(),
        };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// DatetimeField::getLocale()
    pub fn get_locale(&self) -> String {
        self.locale.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| self.current_locale.clone())
    }

    /// DatetimeField::getFrontendFormatter() (the LogicExceptions of HTML5 mode are not ported)
    pub fn get_frontend_formatter(&self) -> IntlDateFormatter {
        let date_length = self.date_length.filter(|l| *l != 0).unwrap_or(intl::MEDIUM);
        let time_length = self.time_length.filter(|l| *l != 0).unwrap_or(intl::MEDIUM);
        let mut formatter = IntlDateFormatter::create(&self.get_locale(), date_length, time_length);
        if self.html5 {
            formatter.set_pattern(ISO_DATETIME_NORMALISED);
        } else if let Some(f) = self.datetime_format.as_deref().filter(|f| !f.is_empty()) {
            formatter.set_pattern(f);
        }
        formatter
    }

    /// DatetimeField::getDatetimeFormat()
    pub fn get_datetime_format(&self) -> String {
        self.datetime_format.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| self.get_frontend_formatter().pattern)
    }

    /// DatetimeField::frontendToInternal()
    pub fn frontend_to_internal(&self, datetime: &PhpValue) -> Option<String> {
        if !datetime.truthy() {
            return None;
        }
        let datetime = datetime.to_php_string();
        let mut from = self.get_frontend_formatter();
        let mut timestamp = from.parse(&datetime);
        if timestamp.is_none() && self.html5 {
            let p = from.pattern.replace(":ss", "");
            from.set_pattern(&p);
            timestamp = from.parse(&datetime);
        }
        Some(internal_formatter().format(&timestamp?)).filter(|s| !s.is_empty())
    }

    /// DatetimeField::internalToFrontend()
    pub fn internal_to_frontend_value(&self, value: &PhpValue) -> Option<String> {
        let datetime = tidy_internal(value, true)?;
        if !datetime.truthy() {
            return None;
        }
        let t = internal_formatter().parse(&datetime.to_php_string())?;
        Some(self.get_frontend_formatter().format(&t)).filter(|s| !s.is_empty())
    }

    /// DatetimeField::setMinDatetime()
    pub fn set_min_datetime(&mut self, v: PhpValue) {
        self.min_datetime = tidy_internal(&v, true).map(|v| v.to_php_string());
    }

    /// DatetimeField::setMaxDatetime()
    pub fn set_max_datetime(&mut self, v: PhpValue) {
        self.max_datetime = tidy_internal(&v, true).map(|v| v.to_php_string());
    }

    fn min_max(&self, v: &Option<String>) -> PhpValue {
        match v {
            Some(v) => self.internal_to_frontend_value(&PhpValue::Str(v.clone())).into(),
            None => PhpValue::Null,
        }
    }
}

/// DatetimeField::getInternalFormatter()
pub fn internal_formatter() -> IntlDateFormatter {
    let mut f = IntlDateFormatter::create(ISO_LOCALE, intl::MEDIUM, intl::MEDIUM);
    f.set_lenient(false);
    f.set_pattern(ISO_DATETIME);
    f
}

/// DatetimeField::tidyInternal(): `None` = null
pub fn tidy_internal(datetime: &PhpValue, return_null_on_failure: bool) -> Option<PhpValue> {
    if datetime.is_null() {
        return None;
    }
    let formatter = internal_formatter();
    let s = datetime.to_php_string();
    match formatter.parse(&s).or_else(|| strtotime(&s, now())) {
        Some(t) => Some(PhpValue::Str(formatter.format(&t))),
        None if return_null_on_failure => None,
        None => Some(datetime.clone()),
    }
}

impl FormFieldTrait for DatetimeField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();
    /// DatetimeField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// DatetimeField::setSubmittedValue()
    fn set_submitted_value(&mut self, value: PhpValue) {
        self.text_field.form_field.value = if value.truthy() { self.frontend_to_internal(&value).into() } else { PhpValue::Null };
    }
    /// DatetimeField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        if value.is_null() {
            self.text_field.form_field.value = PhpValue::Null;
            return;
        }
        let internal = internal_formatter();
        let s = value.to_php_string();
        let epoch = chrono::DateTime::UNIX_EPOCH.naive_utc();
        let mut timestamp = internal.parse(&s);
        if timestamp.is_none_or(|t| t == epoch) {
            let mut fallback = internal_formatter();
            fallback.set_pattern(ISO_DATETIME_NORMALISED);
            timestamp = fallback.parse(&s);
        }
        self.text_field.form_field.value = match timestamp {
            Some(t) => PhpValue::Str(internal.format(&t)),
            None => value,
        };
    }
    /// DatetimeField::getFormattedValue()
    fn get_formatted_value(&self) -> PhpValue {
        self.internal_to_frontend_value(&self.text_field.form_field.value).into()
    }
    /// DatetimeField::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        if self.get_value() == PhpValue::str("") { PhpValue::Null } else { self.text_field.form_field.value.clone() }
    }
    /// DatetimeField::Type()
    fn type_(&self) -> Option<String> {
        Some("text datetime".into())
    }
    /// DatetimeField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = text_field::get_attributes(self, &self.text_field);
        attributes.set("lang", PhpValue::Str(convert_rfc1766(&self.get_locale())));
        if self.html5 {
            attributes.set("min", self.min_max(&self.min_datetime));
            attributes.set("max", self.min_max(&self.max_datetime));
        } else {
            attributes.set("type", PhpValue::str("text"));
        }
        attributes
    }
    /// DatetimeField::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let defaults = text_field::get_schema_data_defaults(self, &self.text_field);
        let data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr).merge(&PhpValue::assoc(vec![
            ("html5", PhpValue::Bool(self.html5)),
            ("min", self.min_max(&self.min_datetime)),
            ("max", self.min_max(&self.max_datetime)),
        ]));
        defaults.merge(&PhpValue::assoc(vec![("lang", PhpValue::Str(convert_rfc1766(&self.get_locale()))), ("data", data)]))
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        let opt = |v: &Option<String>| crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(v.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null));
        match method {
            "getmindatetime" => Some(opt(&self.min_datetime)),
            "getmaxdatetime" => Some(opt(&self.max_datetime)),
            "getfieldvalidatorconverter" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Converter(crate::forms::field_validator_converter::FieldValidatorConverterInterface::get_field_validator_converter(self))),
            _ => text_field::validator_arg(&self.text_field, method),
        }
    }
}

impl crate::forms::field_validator_converter::FieldValidatorConverterInterface for DatetimeField {
    fn internal_to_frontend(&self, value: &PhpValue) -> Option<String> {
        self.internal_to_frontend_value(value)
    }
}
