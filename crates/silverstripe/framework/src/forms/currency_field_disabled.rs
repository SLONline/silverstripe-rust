//! `SilverStripe\Forms\CurrencyField_Disabled` – a disabled currency input.

use super::currency_field::{self, CurrencyField, CURRENCY_FIELD};
use super::currency_field_readonly::format_currency;
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::text_field::{self, TEXT_FIELD};
use crate::core::convert::raw2att;
use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\CurrencyField_Disabled`.
pub const CURRENCY_FIELD_DISABLED: &str = "SilverStripe\\Forms\\CurrencyField_Disabled";
const ANCESTRY: &[&str] = &[CURRENCY_FIELD_DISABLED, CURRENCY_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `CurrencyField_Disabled`: a disabled currency input.
#[derive(Clone)]
pub struct CurrencyFieldDisabled {
    /// The parent class part (`CurrencyField`); PHP inheritance is modelled by embedding.
    pub currency_field: CurrencyField,
}

impl CurrencyFieldDisabled {
    /// CurrencyField::__construct($name) with `$disabled = true`
    pub fn new(name: &str) -> CurrencyFieldDisabled {
        let mut f = CurrencyFieldDisabled { currency_field: CurrencyField::new(name, None, PhpValue::str(""), None) };
        f.currency_field.text_field.form_field.disabled = true;
        f
    }
}

impl FormFieldTrait for CurrencyFieldDisabled {
    crate::form_field_boilerplate!(currency_field.text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// CurrencyField_Disabled::Field()
    fn field(&self, _r: &Renderer, _props: Props) -> String {
        let value = &self.currency_field.text_field.form_field.value;
        let val_for_input = if value.truthy() { raw2att(&format_currency(value)) } else { String::new() };
        format!(
            "<input class=\"text\" type=\"text\" disabled=\"disabled\" name=\"{}\" value=\"{val_for_input}\" />",
            self.currency_field.text_field.form_field.name
        )
    }
    fn set_value(&mut self, value: PhpValue) {
        currency_field::set_value(&mut self.currency_field.text_field, value)
    }
    fn data_value(&self) -> PhpValue {
        currency_field::data_value(&self.currency_field.text_field)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        currency_field::perform_readonly_transformation(self)
    }
    fn type_(&self) -> Option<String> {
        Some("currency text".into())
    }
    fn validate(&self, t: &Translator) -> ValidationResult {
        currency_field::validate(self, &self.currency_field.text_field, t)
    }
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.currency_field.text_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.currency_field.text_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        let mut rules = text_field::get_schema_validation(self, &self.currency_field.text_field);
        rules.set("currency", PhpValue::Bool(true));
        rules
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.currency_field.text_field, method)
    }
}
