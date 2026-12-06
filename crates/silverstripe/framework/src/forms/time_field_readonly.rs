//! `SilverStripe\Forms\TimeField_Readonly` – a read-only, disabled TimeField.

use super::form_field::{self, FieldRc, FormFieldTrait};
use super::text_field::{self, TEXT_FIELD};
use super::time_field::{self, tidy_internal, TimeField, TIME_FIELD};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\TimeField_Readonly`.
pub const TIME_FIELD_READONLY: &str = "SilverStripe\\Forms\\TimeField_Readonly";
const ANCESTRY: &[&str] = &[TIME_FIELD_READONLY, TIME_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `TimeField_Readonly`: a read-only, disabled TimeField.
#[derive(Clone)]
pub struct TimeFieldReadonly {
    /// The parent class part (`TimeField`); PHP inheritance is modelled by embedding.
    pub time_field: TimeField,
}

impl TimeFieldReadonly {
    /// TimeField::__construct($name) with `$readonly = true; $disabled = true`
    pub fn new(name: &str) -> TimeFieldReadonly {
        let mut time_field = TimeField::new(name, None, PhpValue::str(""));
        time_field.text_field.form_field.readonly = true;
        time_field.text_field.form_field.disabled = true;
        TimeFieldReadonly { time_field }
    }
}

impl FormFieldTrait for TimeFieldReadonly {
    crate::form_field_boilerplate!(time_field.text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        self.time_field.text_field.form_field.value = self.time_field.frontend_to_internal(&value);
    }
    fn set_value(&mut self, value: PhpValue) {
        self.time_field.text_field.form_field.value = tidy_internal(&value, false).unwrap_or(PhpValue::Null);
    }
    fn get_formatted_value(&self) -> PhpValue {
        self.time_field.get_formatted_value()
    }
    fn get_value_for_validation(&self) -> PhpValue {
        self.time_field.get_value_for_validation()
    }
    /// TimeField_Readonly::Type()
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }
    fn get_attributes(&self) -> PhpValue {
        time_field::get_attributes(self, &self.time_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        time_field::get_schema_data_defaults(self, &self.time_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.time_field.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        time_field::validator_arg(&self.time_field, method)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        time_field::perform_readonly_transformation(self, &self.time_field)
    }
}
