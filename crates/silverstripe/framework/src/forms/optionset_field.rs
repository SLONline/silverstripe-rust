//! `SilverStripe\Forms\OptionsetField` – a list of radio buttons.

use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use super::select_field::{self, SELECT_FIELD};
use super::single_select_field::{self, SingleSelect, SingleSelectField, SINGLE_SELECT_FIELD};
use crate::core::convert::raw2htmlid;
use crate::model::array_data::ArrayData;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\OptionsetField`.
pub const OPTIONSET_FIELD: &str = "SilverStripe\\Forms\\OptionsetField";
const ANCESTRY: &[&str] = &[OPTIONSET_FIELD, SINGLE_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `OptionsetField`: a list of radio buttons.
#[derive(Clone)]
pub struct OptionsetField {
    /// The parent class part (`SingleSelectField`); PHP inheritance is modelled by embedding.
    pub single_select_field: SingleSelectField,
}

impl OptionsetField {
    /// `OptionsetField::__construct($name, $title = null, $source = [], $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> OptionsetField {
        let mut single_select_field = SingleSelectField::parent(name, title, source);
        single_select_field.select_field.form_field.schema_component = Some("OptionsetField".into());
        let mut f = OptionsetField { single_select_field };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// OptionsetField::getFieldOption()
    fn get_field_option(&self, value: PhpValue, title: &PhpValue, odd: bool) -> Value {
        let sf = &self.single_select_field.select_field;
        ArrayData::new(vec![
            ("ID", Value::text(format!("{}_{}", self.id(), raw2htmlid(&value.to_php_string())))),
            ("Class", Value::text(format!("{} val{}", if odd { "odd" } else { "even" }, raw2htmlid(&value.to_php_string())))),
            ("Role", Value::text("option")),
            ("Name", Value::text(self.get_name())),
            ("Value", form_field::php_to_value(&value)),
            ("Title", form_field::php_to_value(title)),
            ("isChecked", Value::Bool(select_field::is_selected_value(&value, &self.get_value()))),
            ("isDisabled", Value::Bool(select_field::is_disabled_value(self, sf, &value))),
        ])
        .value()
    }
}

impl SingleSelect for OptionsetField {
    fn single_select(&self) -> &SingleSelectField {
        &self.single_select_field
    }
    fn single_select_mut(&mut self) -> &mut SingleSelectField {
        &mut self.single_select_field
    }
}

impl FormFieldTrait for OptionsetField {
    crate::form_field_boilerplate!(single_select_field.select_field.form_field);
    crate::form_field_clone!();
    /// SingleSelectField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        super::single_select_field::perform_readonly_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// OptionsetField::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let mut odd = false;
        let options: Vec<Value> = single_select_field::get_source_empty(self)
            .entries()
            .iter()
            .map(|(k, title)| {
                odd = !odd;
                self.get_field_option(k.to_value(), title, odd)
            })
            .collect();
        props.insert("Options".into(), Value::List(std::rc::Rc::new(options)));
        form_field::field(self, r, props)
    }
    /// OptionsetField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = select_field::get_attributes(self).merge(&PhpValue::assoc(vec![("role", PhpValue::str("listbox"))]));
        attributes.remove("name");
        attributes.remove("required");
        attributes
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
