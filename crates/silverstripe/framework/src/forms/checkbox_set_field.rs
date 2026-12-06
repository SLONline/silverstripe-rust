//! `SilverStripe\Forms\CheckboxSetField` – a list of checkboxes for several values.

use super::form_field::{self, FormFieldTrait, Props, FieldRc};
use super::multi_select_field::{self, MultiSelect, MultiSelectField, MULTI_SELECT_FIELD};
use super::select_field::{self, SELECT_FIELD};
use crate::core::convert::raw2htmlid;
use crate::model::array_data::ArrayData;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\CheckboxSetField`.
pub const CHECKBOX_SET_FIELD: &str = "SilverStripe\\Forms\\CheckboxSetField";
const ANCESTRY: &[&str] = &[CHECKBOX_SET_FIELD, MULTI_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `CheckboxSetField`: a list of checkboxes for several values.
#[derive(Clone)]
pub struct CheckboxSetField {
    /// The parent class part (`MultiSelectField`); PHP inheritance is modelled by embedding.
    pub multi_select_field: MultiSelectField,
}

impl CheckboxSetField {
    /// SelectField::__construct($name, $title = null, $source = [], $value = null)
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> CheckboxSetField {
        let mut f = CheckboxSetField { multi_select_field: MultiSelectField::parent(name, title, source) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// CheckboxSetField::getOptions()
    pub fn get_options(&self) -> Vec<Value> {
        let selected = self.get_value_array();
        let defaults = &self.multi_select_field.default_items;
        let disabled_items = self.get_disabled_items();
        let form_id = self.id();
        let name = self.get_name();
        let mut odd = false;
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"[^a-zA-Z0-9\-_]").unwrap());
        self.multi_select_field
            .select_field
            .source
            .entries()
            .iter()
            .map(|(k, title)| {
                let value = k.to_value();
                let v = value.to_php_string();
                odd = !odd;
                let checked = multi_select_field::in_list(&value, &selected) || multi_select_field::in_list(&value, defaults);
                let disabled = self.is_disabled() || multi_select_field::in_list(&value, &disabled_items);
                ArrayData::new(vec![
                    ("ID", Value::text(raw2htmlid(&format!("{form_id}_{v}")))),
                    ("Class", Value::text(format!("{} val{}", if odd { "odd" } else { "even" }, re.replace_all(&v, "_")))),
                    ("Role", Value::text("option")),
                    ("Name", Value::text(format!("{name}[{v}]"))),
                    ("Value", form_field::php_to_value(&value)),
                    ("Title", form_field::php_to_value(title)),
                    ("isChecked", Value::Bool(checked)),
                    ("isDisabled", Value::Bool(disabled)),
                ])
                .value()
            })
            .collect()
    }
}

impl MultiSelect for CheckboxSetField {
    fn multi_select(&self) -> &MultiSelectField {
        &self.multi_select_field
    }
    fn multi_select_mut(&mut self) -> &mut MultiSelectField {
        &mut self.multi_select_field
    }
}

impl FormFieldTrait for CheckboxSetField {
    /// MultiSelectField::saveInto()
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        super::multi_select_field::save_into(self, ds, record)
    }
    crate::form_field_boilerplate!(multi_select_field.select_field.form_field);
    crate::form_field_clone!();
    /// MultiSelectField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        super::multi_select_field::perform_readonly_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// CheckboxSetField::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        props.insert("Options".into(), Value::List(std::rc::Rc::new(self.get_options())));
        form_field::field(self, r, props)
    }
    /// CheckboxSetField::Type()
    fn type_(&self) -> Option<String> {
        Some("optionset checkboxset".into())
    }
    /// CheckboxSetField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut a = select_field::get_attributes(self).merge(&PhpValue::assoc(vec![("role", PhpValue::str("listbox"))]));
        a.remove("name");
        a.remove("required");
        a.remove("aria-required");
        a
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        multi_select_field::set_submitted_value(self, value)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        select_field::get_schema_state_defaults(self, &self.multi_select_field.select_field)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        multi_select_field::get_value_for_validation(self)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        select_field::validator_arg(&self.multi_select_field.select_field, method)
    }
}
