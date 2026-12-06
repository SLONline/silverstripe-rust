//! `SilverStripe\Forms\SingleLookupField` – the read-only version of a SingleSelectField.

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::lookup_field::{none_label, LOOKUP_FIELD};
use super::select_field::SELECT_FIELD;
use super::single_select_field::{self, SingleSelect, SingleSelectField, SINGLE_SELECT_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::dbfield::raw2xml;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\SingleLookupField`.
pub const SINGLE_LOOKUP_FIELD: &str = "SilverStripe\\Forms\\SingleLookupField";
const ANCESTRY: &[&str] = &[SINGLE_LOOKUP_FIELD, SINGLE_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `SingleLookupField`: the read-only version of a SingleSelectField.
#[derive(Clone)]
pub struct SingleLookupField {
    /// The parent class part (`SingleSelectField`); PHP inheritance is modelled by embedding.
    pub single_select_field: SingleSelectField,
}

impl SingleLookupField {
    /// SelectField::__construct($name, $title = null, $source = [], $value = null) with `$readonly = true`
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> SingleLookupField {
        let mut ssf = SingleSelectField::parent(name, title, source);
        ssf.select_field.form_field.readonly = true;
        let mut f = SingleLookupField { single_select_field: ssf };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// SingleLookupField::valueToLabel()
    fn value_to_label(&self) -> Option<PhpValue> {
        let value = &self.single_select_field.select_field.form_field.value;
        let key = if value.is_null() { String::new() } else { value.to_php_string() };
        self.single_select_field.select_field.source.get(&key).cloned()
    }
}

impl SingleSelect for SingleLookupField {
    fn single_select(&self) -> &SingleSelectField {
        &self.single_select_field
    }
    fn single_select_mut(&mut self) -> &mut SingleSelectField {
        &mut self.single_select_field
    }
    /// SingleLookupField::getHasEmptyDefault()
    fn get_has_empty_default(&self) -> bool {
        false
    }
}

impl FormFieldTrait for SingleLookupField {
    /// saveInto() does nothing
    fn save_into(&self, _ds: &crate::orm::DataStore, _record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        Ok(())
    }
    crate::form_field_boilerplate!(single_select_field.select_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// SingleLookupField::Field() (template: getTemplate() ?: LookupField)
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let (attr_value, input_value) = match self.value_to_label() {
            Some(label) => (raw2xml(&label.to_php_string()), form_field::php_to_value(&self.single_select_field.select_field.form_field.value)),
            None => (none_label(r), Value::text("")),
        };
        props.insert("AttrValue".into(), Value::html(attr_value));
        props.insert("InputValue".into(), input_value);
        let custom = self.base().template.clone().unwrap_or_else(|| LOOKUP_FIELD.into());
        let t = form_field::templates(self, Some(&custom), "");
        crate::view::dbfield::php_trim(&form_field::render_with(self, r, &t, props)).to_string()
    }
    /// SingleLookupField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    /// SingleLookupField::Type()
    fn type_(&self) -> Option<String> {
        Some("single-lookup readonly".into())
    }
    /// SingleLookupField::getFormattedValue()
    fn get_formatted_value(&self) -> PhpValue {
        match self.value_to_label() {
            Some(label) if !label.is_null() => label,
            _ => self.get_value(),
        }
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        single_select_field::get_schema_state_defaults(self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        single_select_field::get_schema_data_defaults(self)
    }
    fn get_attributes(&self) -> PhpValue {
        super::select_field::get_attributes(self)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        single_select_field::get_value_for_validation(self)
    }
}
