//! `SilverStripe\Forms\NumericField` – a TextField for numbers, parsed and formatted with NumberFormatter.
//!
//! NumberFormatter is implemented for the `en_US` DECIMAL style (grouping `,`, decimal `.`), the default
//! locale of the project; other locales use the same symbols until their number data is generated.

use super::form_field::{self, FormField, FormFieldTrait, FieldRc};
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::forms::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_ops::float_to_string;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Forms\NumericField`.
pub const NUMERIC_FIELD: &str = "SilverStripe\\Forms\\NumericField";
const ANCESTRY: &[&str] = &[NUMERIC_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// NumericField::REMOVED_GROUP_SEPARATORS
const REMOVED_GROUP_SEPARATORS: [char; 5] = [' ', '\u{00A0}', '\u{202F}', '\'', '\u{2019}'];

/// `NumericField`: a TextField for numbers, parsed and formatted with NumberFormatter.
#[derive(Clone)]
pub struct NumericField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    /// `$originalValue`: the value as submitted, used when validating the format.
    pub original_value: PhpValue,
    /// `$locale`: overrides the current locale (None: current locale).
    pub locale: Option<String>,
    /// `$html5`: use the HTML5 number input (disables localised formatting; default false).
    pub html5: bool,
    /// `null` = any number of decimals
    pub scale: Option<i64>,
}

impl NumericField {
    /// NumericField::__construct($name, $title = null, $value = null, $maxLength = null)
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, max_length: Option<i64>) -> NumericField {
        let mut text_field = TextField::parent(name, title, max_length);
        text_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_DECIMAL.into());
        text_field.form_field.input_type = "number".into();
        let mut f = NumericField { text_field, original_value: PhpValue::Null, locale: None, html5: false, scale: Some(0) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// NumericField::cast()
    pub fn cast(&self, value: &PhpValue) -> PhpValue {
        match value {
            PhpValue::Bool(false) => return PhpValue::Bool(false),
            PhpValue::Null => return PhpValue::Null,
            PhpValue::Str(s) if s.is_empty() => return PhpValue::Null,
            _ => {}
        }
        if !value.is_numeric() {
            return value.clone();
        }
        let n = value.as_number().unwrap();
        if self.scale == Some(0) {
            PhpValue::Str((n.trunc() as i64).to_string())
        } else {
            PhpValue::Str(float_to_string(n))
        }
    }

    /// NumberFormatter::parse() of the DECIMAL formatter (TYPE_INT64 for scale 0, else TYPE_DOUBLE) of the whole
    /// string
    fn parse(&self, s: &str) -> Option<f64> {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"^([-\x{2212}])?(\d{1,3}(?:,\d{3})+|\d*)(\.\d*)?([eE][-+]?\d+)?$").unwrap());
        let c = re.captures(s)?;
        let int = c.get(2).map_or("", |m| m.as_str()).replace(',', "");
        let frac = c.get(3).map_or("", |m| m.as_str());
        if int.is_empty() && frac.len() <= 1 {
            return None;
        }
        let exp = c.get(4).map_or("", |m| m.as_str());
        let mut n: f64 = format!("{}{}{}", if int.is_empty() { "0" } else { &int }, if frac == "." { "" } else { frac }, exp).parse().ok()?;
        if c.get(1).is_some() {
            n = -n;
        }
        if self.scale == Some(0) {
            n = n.trunc();
        }
        Some(n)
    }

    /// NumberFormatter::format() (DECIMAL, en_US symbols, HALF_EVEN rounding)
    fn format(&self, n: f64) -> String {
        let (digits, min_frac, always_point) = match self.scale {
            Some(0) => (0usize, 0usize, false),
            Some(s) => (s.max(0) as usize, s.max(0) as usize, true),
            None => (3, 1, true),
        };
        let s = format!("{:.*}", digits, n.abs());
        let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
        let mut frac = frac.to_string();
        while frac.len() > min_frac && frac.ends_with('0') {
            frac.pop();
        }
        let grouping = !self.html5;
        let mut int_out = String::new();
        for (i, ch) in int.chars().enumerate() {
            if grouping && i > 0 && (int.len() - i) % 3 == 0 {
                int_out.push(',');
            }
            int_out.push(ch);
        }
        let negative = n < 0.0 && (int.chars().any(|c| c != '0') || frac.chars().any(|c| c != '0'));
        let mut out = String::new();
        if negative {
            out.push('-');
        }
        out.push_str(&int_out);
        if !frac.is_empty() || (always_point && digits > 0) {
            out.push('.');
            out.push_str(&frac);
        }
        out
    }

    /// NumericField::getStep()
    pub fn get_step(&self) -> String {
        match self.scale {
            None => "any".into(),
            Some(0) => "1".into(),
            Some(s) => format!("0.{}1", "0".repeat((s - 1).max(0) as usize)),
        }
    }
}

impl FormFieldTrait for NumericField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// NumericField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        self.original_value = value.clone();
        self.text_field.form_field.value = self.cast(&value);
    }
    /// NumericField::setSubmittedValue()
    fn set_submitted_value(&mut self, value: PhpValue) {
        if value.is_null() {
            self.text_field.form_field.value = PhpValue::Null;
            return;
        }
        self.original_value = value.clone();
        let mut value = value;
        if let PhpValue::Str(s) = &value {
            if s.is_empty() {
                self.text_field.form_field.value = PhpValue::Null;
                return;
            }
            let to_parse = if self.html5 { s.clone() } else { s.chars().filter(|c| !REMOVED_GROUP_SEPARATORS.contains(c)).collect() };
            value = match self.parse(&to_parse) {
                Some(n) if self.scale == Some(0) => PhpValue::Int(n as i64),
                Some(n) => PhpValue::Float(n),
                None => PhpValue::Bool(false),
            };
        }
        self.text_field.form_field.value = self.cast(&value);
    }
    /// NumericField::getFormattedValue()
    fn get_formatted_value(&self) -> PhpValue {
        let v = &self.text_field.form_field.value;
        if !v.is_string() && !v.is_numeric() && *v != PhpValue::Bool(true) {
            return self.original_value.clone();
        }
        match v.as_number() {
            Some(n) => PhpValue::Str(self.format(n)),
            None => PhpValue::Str(self.format(if v.truthy() { 1.0 } else { 0.0 })),
        }
    }
    /// NumericField::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        match self.get_value() {
            PhpValue::Bool(false) => PhpValue::Null,
            v => v,
        }
    }
    /// NumericField::validate(): field validators, then "Invalid number" for an unparseable value
    fn validate(&self, t: &Translator) -> ValidationResult {
        let mut result = form_field::validate(self, t);
        if self.get_value() == PhpValue::Bool(false) {
            let m = t.t("SilverStripe\\Forms\\NumericField.INVALID", "Invalid number", &[]);
            result.add_field_error_cast(&self.get_name(), &m, TYPE_ERROR, CAST_TEXT);
        }
        result
    }
    /// NumericField::Type()
    fn type_(&self) -> Option<String> {
        Some("numeric text".into())
    }
    /// NumericField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = text_field::get_attributes(self, &self.text_field);
        if self.html5 {
            attributes.set("step", PhpValue::Str(self.get_step()));
        } else {
            attributes.set("type", PhpValue::str("text"));
        }
        attributes
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    /// NumericField::getSchemaValidation()
    fn get_schema_validation(&self) -> PhpValue {
        let mut rules = text_field::get_schema_validation(self, &self.text_field);
        rules.set("numeric", PhpValue::Bool(true));
        rules
    }
    /// NumericField::dataValue()
    fn data_value(&self) -> PhpValue {
        self.cast(&self.get_value())
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
}

#[allow(unused)]
fn _unused(_: &FormField) {}
