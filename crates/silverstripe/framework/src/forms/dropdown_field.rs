//! `SilverStripe\Forms\DropdownField` – `<select>` with one value.

use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use super::select_field::{self, SELECT_FIELD};
use super::single_select_field::{self, SingleSelect, SingleSelectField, SINGLE_SELECT_FIELD};
use crate::model::array_data::ArrayData;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\DropdownField`.
pub const DROPDOWN_FIELD: &str = "SilverStripe\\Forms\\DropdownField";
const ANCESTRY: &[&str] = &[DROPDOWN_FIELD, SINGLE_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `DropdownField`: `<select>` with one value.
#[derive(Clone)]
pub struct DropdownField {
    /// The parent class part (`SingleSelectField`); PHP inheritance is modelled by embedding.
    pub single_select_field: SingleSelectField,
}

impl DropdownField {
    /// DropdownField::__construct($name, $title = null, $source = [], $value = null)
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> DropdownField {
        let mut f = DropdownField { single_select_field: SingleSelectField::parent(name, title, source) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// DropdownField::getFieldOption()
    fn get_field_option(&self, value: PhpValue, title: &PhpValue) -> Value {
        let sf = &self.single_select_field.select_field;
        let selected = select_field::is_selected_value(&value, &self.get_value());
        let disabled = select_field::is_disabled_value(self, sf, &value)
            && !title.loose_eq(&PhpValue::str(self.single_select_field.empty_string.as_str()));
        ArrayData::new(vec![
            ("Title", Value::text(title.to_php_string())),
            ("Value", form_field::php_to_value(&value)),
            ("Selected", Value::Bool(selected)),
            ("Disabled", if disabled { Value::text("disabled") } else { Value::Bool(false) }),
        ])
        .value()
    }
}

impl SingleSelect for DropdownField {
    fn single_select(&self) -> &SingleSelectField {
        &self.single_select_field
    }
    fn single_select_mut(&mut self) -> &mut SingleSelectField {
        &mut self.single_select_field
    }
    /// DropdownField::getHasEmptyDefault()
    fn get_has_empty_default(&self) -> bool {
        self.single_select_field.has_empty_default || self.as_dyn().required()
    }
}

impl FormFieldTrait for DropdownField {
    crate::form_field_boilerplate!(single_select_field.select_field.form_field);
    crate::form_field_clone!();
    /// SingleSelectField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        super::single_select_field::perform_readonly_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// DropdownField::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let options: Vec<Value> = single_select_field::get_source_empty(self)
            .entries()
            .iter()
            .map(|(k, title)| self.get_field_option(k.to_value(), title))
            .collect();
        props.insert("Options".into(), Value::List(std::rc::Rc::new(options)));
        form_field::field(self, r, props)
    }
    fn get_attributes(&self) -> PhpValue {
        select_field::get_attributes(self)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        single_select_field::get_schema_state_defaults(self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        single_select_field::get_schema_data_defaults(self)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        single_select_field::get_value_for_validation(self)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        select_field::validator_arg(&self.single_select_field.select_field, method)
    }
}

#[allow(unused)]
fn _unused(_: &FormField) {}
