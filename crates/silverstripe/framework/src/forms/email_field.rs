//! `SilverStripe\Forms\EmailField` – a TextField with `type="email"` and e-mail validation.

use super::form_field::{self, FormFieldTrait};
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\EmailField`.
pub const EMAIL_FIELD: &str = "SilverStripe\\Forms\\EmailField";
const ANCESTRY: &[&str] = &[EMAIL_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `EmailField`: a TextField with `type="email"` and e-mail validation.
#[derive(Clone)]
pub struct EmailField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
}

impl EmailField {
    /// `EmailField::__construct($name, $title = null, $value = '', $maxLength = null)` (TextField constructor) with
    /// `type="email"`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, max_length: Option<i64>) -> EmailField {
        let mut text_field = TextField::parent(name, title, max_length);
        text_field.form_field.input_type = "email".into();
        let mut f = EmailField { text_field };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

impl FormFieldTrait for EmailField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// EmailField::Type()
    fn type_(&self) -> Option<String> {
        Some("email text".into())
    }
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.text_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    /// EmailField::getSchemaValidation()
    fn get_schema_validation(&self) -> PhpValue {
        let mut rules = text_field::get_schema_validation(self, &self.text_field);
        rules.set("email", PhpValue::Bool(true));
        rules
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
}
