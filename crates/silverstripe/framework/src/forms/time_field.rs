//! `SilverStripe\Forms\TimeField` – a time input. HTML5 mode (the default) uses ISO `HH:mm:ss` both ways; with
//! setHTML5(false) the value is shown and parsed in the locale's IntlDateFormatter time pattern.

use chrono::NaiveDateTime;

use super::date_field::{convert_rfc1766, ISO_LOCALE};
use super::form_field::{self, FieldRc, FormFieldTrait};
use super::time_field_readonly::TimeFieldReadonly;
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::intl_date_formatter::{self as intl, IntlDateFormatter};
use crate::php_ops::strtotime;
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\TimeField`.
pub const TIME_FIELD: &str = "SilverStripe\\Forms\\TimeField";
const ANCESTRY: &[&str] = &[TIME_FIELD, TEXT_FIELD, form_field::FORM_FIELD];
/// DBTime::ISO_TIME
pub const ISO_TIME: &str = "HH:mm:ss";

/// `TimeField`: a time input.
#[derive(Clone)]
pub struct TimeField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    /// `$locale`: overrides the current locale (None: current locale).
    pub locale: Option<String>,
    /// `$timeFormat`: overrides the locale's time format (None: the locale's).
    pub time_format: Option<String>,
    /// IntlDateFormatter style (0 FULL … 3 SHORT)
    pub time_length: Option<i64>,
    /// `$timezone`: custom timezone of the value.
    pub timezone: Option<String>,
    /// `$html5`: use the HTML5 time input with ISO 8601 times (default true).
    pub html5: bool,
    /// i18n::get_locale()
    pub current_locale: String,
}

/// DBDatetime::now()
pub fn now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

impl TimeField {
    /// `TimeField::__construct($name, $title = null, $value = '')`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> TimeField {
        let mut text_field = TextField::parent(name, title, None);
        text_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_TIME.into());
        text_field.form_field.input_type = "time".into();
        let mut f = TimeField {
            text_field,
            locale: None,
            time_format: None,
            time_length: None,
            timezone: None,
            html5: true,
            current_locale: ISO_LOCALE.into(),
        };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// TimeField::getLocale()
    pub fn get_locale(&self) -> String {
        self.locale.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| self.current_locale.clone())
    }

    /// TimeField::getTimeLength()
    pub fn get_time_length(&self) -> i64 {
        self.time_length.filter(|l| *l != 0).unwrap_or(intl::MEDIUM)
    }

    /// TimeField::getTimeFormat()
    pub fn get_time_format(&self) -> String {
        if self.html5 {
            return ISO_TIME.into();
        }
        self.time_format.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| self.get_frontend_formatter().pattern)
    }

    /// TimeField::getFrontendFormatter() (the LogicExceptions of HTML5 mode with a custom format are not ported)
    pub fn get_frontend_formatter(&self) -> IntlDateFormatter {
        let mut formatter = IntlDateFormatter::create(&self.get_locale(), intl::NONE, self.get_time_length());
        if self.html5 {
            formatter.set_pattern(ISO_TIME);
        } else if let Some(f) = self.time_format.as_deref().filter(|f| !f.is_empty()) {
            formatter.set_pattern(f);
        }
        formatter
    }

    /// TimeField::getMidnight()
    pub fn get_midnight(&self) -> String {
        self.get_frontend_formatter().format(&now().date().and_hms_opt(0, 0, 0).unwrap())
    }

    /// TimeField::frontendToInternal()
    pub fn frontend_to_internal(&self, time: &PhpValue) -> PhpValue {
        if !time.truthy() {
            return PhpValue::Null;
        }
        let time = time.to_php_string();
        let mut from = self.get_frontend_formatter();
        let mut timestamp = from.parse(&time);
        if timestamp.is_none() && self.html5 {
            from.set_pattern(&ISO_TIME.replace(":ss", ""));
            timestamp = from.parse(&time);
        }
        match timestamp {
            Some(t) => PhpValue::Str(internal_formatter().format(&t)),
            None => PhpValue::Null,
        }
    }

    /// TimeField::internalToFrontend()
    pub fn internal_to_frontend_value(&self, value: &PhpValue) -> Option<String> {
        let time = tidy_internal(value, true)?.to_php_string();
        if !PhpValue::Str(time.clone()).truthy() {
            return None;
        }
        let t = internal_formatter().parse(&time)?;
        Some(self.get_frontend_formatter().format(&t))
    }
}

/// TimeField::getInternalFormatter()
pub fn internal_formatter() -> IntlDateFormatter {
    let mut f = IntlDateFormatter::create(ISO_LOCALE, intl::NONE, intl::MEDIUM);
    f.set_lenient(false);
    f.set_pattern(ISO_TIME);
    f
}

/// TimeField::tidyInternal(): `None` = null
pub fn tidy_internal(time: &PhpValue, return_null_on_failure: bool) -> Option<PhpValue> {
    if time.is_null() {
        return None;
    }
    let formatter = internal_formatter();
    let s = time.to_php_string();
    match formatter.parse(&s).or_else(|| strtotime(&s, now())) {
        Some(t) => Some(PhpValue::Str(formatter.format(&t))),
        None if return_null_on_failure => None,
        None => Some(time.clone()),
    }
}

impl FormFieldTrait for TimeField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// TimeField::setSubmittedValue()
    fn set_submitted_value(&mut self, value: PhpValue) {
        self.text_field.form_field.value = self.frontend_to_internal(&value);
    }
    /// TimeField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        self.text_field.form_field.value = tidy_internal(&value, false).unwrap_or(PhpValue::Null);
    }
    /// TimeField::getFormattedValue()
    fn get_formatted_value(&self) -> PhpValue {
        match self.internal_to_frontend_value(&self.text_field.form_field.value) {
            Some(l) if PhpValue::Str(l.clone()).truthy() => PhpValue::Str(l),
            _ => PhpValue::Str(self.get_midnight()),
        }
    }
    /// TimeField::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        if self.get_value() == PhpValue::str("") { PhpValue::Null } else { self.text_field.form_field.value.clone() }
    }
    /// TimeField::Type()
    fn type_(&self) -> Option<String> {
        Some("time text".into())
    }
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self, self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self, self)
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        validator_arg(self, method)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self, self)
    }
}

/// TimeField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait, tf: &TimeField) -> PhpValue {
    let mut attributes = text_field::get_attributes(this, &tf.text_field);
    if !tf.html5 {
        attributes.set("type", PhpValue::str("text"));
    }
    attributes
}

/// TimeField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, tf: &TimeField) -> PhpValue {
    let defaults = text_field::get_schema_data_defaults(this, &tf.text_field);
    let data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr).merge(&PhpValue::assoc(vec![("html5", PhpValue::Bool(tf.html5))]));
    defaults.merge(&PhpValue::assoc(vec![("lang", PhpValue::Str(convert_rfc1766(&tf.get_locale()))), ("data", data)]))
}


/// TimeField::performReadonlyTransformation(): a TimeField_Readonly copy with the same settings
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait, tf: &TimeField) -> FieldRc {
    let field = form_field::casted_copy(this, form_field::rc(TimeFieldReadonly::new(&tf.text_field.form_field.name)));
    {
        let mut f = field.borrow_mut();
        let r = f.downcast_mut::<TimeFieldReadonly>().unwrap();
        r.time_field.text_field.form_field.value = PhpValue::Bool(false);
        r.time_field.html5 = tf.html5;
        r.time_field.time_format = tf.time_format.clone();
        r.time_field.timezone = tf.timezone.clone();
        r.time_field.locale = tf.locale.clone();
        r.time_field.time_length = tf.time_length;
        f.set_value(tf.text_field.form_field.value.clone());
    }
    field
}

impl crate::forms::field_validator_converter::FieldValidatorConverterInterface for TimeField {
    fn internal_to_frontend(&self, value: &PhpValue) -> Option<String> {
        self.internal_to_frontend_value(value)
    }
}

/// The arg calls of TimeField's `$field_validators`: TextField's and getFieldValidatorConverter()
pub fn validator_arg(tf: &TimeField, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
    match method {
        "getfieldvalidatorconverter" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Converter(crate::forms::field_validator_converter::FieldValidatorConverterInterface::get_field_validator_converter(tf))),
        _ => text_field::validator_arg(&tf.text_field, method),
    }
}
