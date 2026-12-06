//! `SilverStripe\Forms\CurrencyField` – a TextField holding a currency amount (`$1,234.50`).

use super::currency_field_disabled::CurrencyFieldDisabled;
use super::currency_field_readonly::CurrencyFieldReadonly;
use super::form_field::{self, FieldRc, FormFieldTrait};
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::forms::validation::ValidationResult;
use crate::php_ops::{float_cast_str, number_format};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Forms\CurrencyField`.
pub const CURRENCY_FIELD: &str = "SilverStripe\\Forms\\CurrencyField";
const ANCESTRY: &[&str] = &[CURRENCY_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `DBCurrency.currency_symbol` (default config)
pub const CURRENCY_SYMBOL: &str = "$";

/// `CurrencyField`: a TextField holding a currency amount (`$1,234.50`).
#[derive(Clone)]
pub struct CurrencyField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
}

impl CurrencyField {
    /// TextField::__construct($name, $title = null, $value = '', $maxLength = null)
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, max_length: Option<i64>) -> CurrencyField {
        let mut f = CurrencyField { text_field: TextField::parent(name, title, max_length) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

/// `preg_replace('/[^0-9.\-]/', '', $value)`
pub fn strip_non_numeric(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect()
}

/// CurrencyField::validate(): the field validators, then the currency format check
pub fn validate(this: &dyn FormFieldTrait, tf: &TextField, t: &Translator) -> ValidationResult {
    let mut result = form_field::validate(this, t);
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        let s = regex::escape(CURRENCY_SYMBOL);
        regex::Regex::new(&format!(r"^\s*(\-?{s}?|{s}\-?)?(\d{{1,3}}(\,\d{{3}})*|(\d+))(\.\d{{2}})?\s*$")).unwrap()
    });
    let v = &tf.form_field.value;
    if v.truthy() && !re.is_match(&v.to_php_string()) {
        let m = t.t("SilverStripe\\Forms\\Form.VALIDCURRENCY", "Please enter a valid currency", &[]);
        result.add_field_error(&tf.form_field.name, &m, "validation");
    }
    result
}

/// CurrencyField::setValue()
pub fn set_value(tf: &mut TextField, value: PhpValue) {
    let value = if value.truthy() { value.to_php_string() } else { "0".into() };
    tf.form_field.value = PhpValue::Str(format!("{CURRENCY_SYMBOL}{}", number_format(float_cast_str(&strip_non_numeric(&value)), 2)));
}

/// CurrencyField::dataValue()
pub fn data_value(tf: &TextField) -> PhpValue {
    let v = &tf.form_field.value;
    if v.truthy() {
        return PhpValue::Str(strip_non_numeric(&v.to_php_string()));
    }
    PhpValue::Float(0.0)
}

/// CurrencyField::performReadonlyTransformation()
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait) -> FieldRc {
    form_field::casted_copy(this, form_field::rc(CurrencyFieldReadonly::new(&this.base().name)))
}

impl FormFieldTrait for CurrencyField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn set_value(&mut self, value: PhpValue) {
        set_value(&mut self.text_field, value)
    }
    fn data_value(&self) -> PhpValue {
        data_value(&self.text_field)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self)
    }
    /// FormField::performDisabledTransformation(): CurrencyField_Disabled exists
    fn perform_disabled_transformation(&self) -> FieldRc {
        let clone = form_field::casted_copy(self, form_field::rc(CurrencyFieldDisabled::new(&self.text_field.form_field.name)));
        clone.borrow_mut().set_disabled(true);
        clone
    }
    /// CurrencyField::Type()
    fn type_(&self) -> Option<String> {
        Some("currency text".into())
    }
    fn validate(&self, t: &Translator) -> ValidationResult {
        validate(self, &self.text_field, t)
    }
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.text_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    /// CurrencyField::getSchemaValidation()
    fn get_schema_validation(&self) -> PhpValue {
        let mut rules = text_field::get_schema_validation(self, &self.text_field);
        rules.set("currency", PhpValue::Bool(true));
        rules
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
}
