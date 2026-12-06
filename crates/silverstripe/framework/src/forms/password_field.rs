//! `SilverStripe\Forms\PasswordField` – a TextField with `type="password"` that does not render its value.

use super::form_field::{self, FormFieldTrait, FieldRc};
use super::text_field::{self, TextField, TEXT_FIELD};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\PasswordField`.
pub const PASSWORD_FIELD: &str = "SilverStripe\\Forms\\PasswordField";
const ANCESTRY: &[&str] = &[PASSWORD_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `PasswordField.autocomplete` config (not set in the framework)
pub static AUTOCOMPLETE: bool = false;

/// `PasswordField`: a TextField with `type="password"` that does not render its value.
#[derive(Clone)]
pub struct PasswordField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    /// `$allowValuePostback`: whether the field renders a value (e.g. posted form data) in its `value` attribute.
    pub allow_value_postback: bool,
}

impl PasswordField {
    /// PasswordField::__construct($name, $title = null, $value = '')
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> PasswordField {
        let mut text_field = TextField::parent(name, title, None);
        text_field.form_field.input_type = "password".into();
        let mut f = PasswordField { text_field, allow_value_postback: false };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

impl FormFieldTrait for PasswordField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();
    /// PasswordField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        let field = form_field::casted_copy(self, form_field::rc(super::readonly_field::ReadonlyField::new(&self.text_field.form_field.name, None, PhpValue::Null)));
        field.borrow_mut().set_value(PhpValue::str("*****"));
        field
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// PasswordField::Type()
    fn type_(&self) -> Option<String> {
        Some("text password".into())
    }
    /// PasswordField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = PhpValue::arr();
        if !self.allow_value_postback {
            attributes.set("value", PhpValue::Null);
        }
        attributes.set("autocomplete", PhpValue::str(if AUTOCOMPLETE { "on" } else { "off" }));
        text_field::get_attributes(self, &self.text_field).merge(&attributes)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
}
