//! `SilverStripe\Forms\GroupedDropdownField` – a DropdownField whose source may nest option groups
//! (`'Group' => [value => title, …]`), rendered as `<optgroup>`s.

use std::rc::Rc;

use super::dropdown_field::{DropdownField, DROPDOWN_FIELD};
use super::form_field::{self, FieldRc, FormFieldTrait};
use super::select_field::{self, SELECT_FIELD};
use super::single_select_field::{self, SingleSelect, SingleSelectField, SINGLE_SELECT_FIELD};
use crate::model::array_data::ArrayData;
use crate::php_serialize::{Key, PhpValue};
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\GroupedDropdownField`.
pub const GROUPED_DROPDOWN_FIELD: &str = "SilverStripe\\Forms\\GroupedDropdownField";
const ANCESTRY: &[&str] = &[GROUPED_DROPDOWN_FIELD, DROPDOWN_FIELD, SINGLE_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `GroupedDropdownField`: a DropdownField whose source may nest option groups (`'Group' => [value => title, …]`),
/// rendered as `<optgroup>`s.
#[derive(Clone)]
pub struct GroupedDropdownField {
    /// The parent class part (`DropdownField`); PHP inheritance is modelled by embedding.
    pub dropdown_field: DropdownField,
}

impl GroupedDropdownField {
    /// DropdownField::__construct($name, $title = null, $source = [], $value = null)
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> GroupedDropdownField {
        let mut dropdown_field = DropdownField::new(name, title, source, PhpValue::Null);
        let sf = &mut dropdown_field.single_select_field.select_field;
        sf.grouped_source_values = true;
        sf.form_field.schema_data_type = Some("GroupedDropdownField".into());
        let mut f = GroupedDropdownField { dropdown_field };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// GroupedDropdownField::getFieldOption(): a group (an array of options) is an ArrayData with its title
    /// and the options
    fn get_field_option(&self, value_or_group: PhpValue, title_or_options: &PhpValue) -> Value {
        // Return flat option
        if !title_or_options.is_array() {
            // DropdownField::getFieldOption()
            let dd = &self.dropdown_field;
            let sf = &dd.single_select_field.select_field;
            let selected = select_field::is_selected_value(&value_or_group, &self.get_value());
            let disabled = select_field::is_disabled_value(self, sf, &value_or_group)
                && !title_or_options.loose_eq(&PhpValue::str(dd.single_select_field.empty_string.as_str()));
            return ArrayData::new(vec![
                ("Title", Value::text(title_or_options.to_php_string())),
                ("Value", form_field::php_to_value(&value_or_group)),
                ("Selected", Value::Bool(selected)),
                ("Disabled", if disabled { Value::text("disabled") } else { Value::Bool(false) }),
            ])
            .value();
        }
        // Build children from options list
        let options: Vec<Value> =
            title_or_options.entries().iter().map(|(k, title)| self.get_field_option(k.to_value(), title)).collect();
        ArrayData::new(vec![("Title", form_field::php_to_value(&value_or_group)), ("Options", Value::List(Rc::new(options)))]).value()
    }
}

impl SingleSelect for GroupedDropdownField {
    fn single_select(&self) -> &SingleSelectField {
        &self.dropdown_field.single_select_field
    }
    fn single_select_mut(&mut self) -> &mut SingleSelectField {
        &mut self.dropdown_field.single_select_field
    }
    /// DropdownField::getHasEmptyDefault()
    fn get_has_empty_default(&self) -> bool {
        self.dropdown_field.single_select_field.has_empty_default || self.as_dyn().required()
    }
}

impl FormFieldTrait for GroupedDropdownField {
    crate::form_field_boilerplate!(dropdown_field.single_select_field.select_field.form_field);
    crate::form_field_clone!();
    /// GroupedDropdownField::performReadonlyTransformation(): the lookup field with the flattened source
    fn perform_readonly_transformation(&self) -> FieldRc {
        let field = single_select_field::perform_readonly_transformation(self);
        {
            let mut f = field.borrow_mut();
            if let Some(l) = f.downcast_mut::<super::single_lookup_field::SingleLookupField>() {
                l.single_select_field.select_field.set_source(flatten(&self.dropdown_field.single_select_field.select_field.source));
            }
        }
        field
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// GroupedDropdownField::Type()
    fn type_(&self) -> Option<String> {
        Some("groupeddropdown dropdown".into())
    }
    /// DropdownField::Field(): `$Options` is looked up on the field (a property passed to the template would
    /// stay in the scope of the recursive option include)
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "options" => {
                let options: Vec<Value> =
                    single_select_field::get_source_empty(self).entries().iter().map(|(k, title)| self.get_field_option(k.to_value(), title)).collect();
                Some(Value::List(Rc::new(options)))
            }
            _ => form_field::lookup(self, name, args, r),
        }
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
        select_field::validator_arg(&self.dropdown_field.single_select_field.select_field, method)
    }
}

/// ArrayLib::flatten($array): the scalar values of the nested arrays by their keys
pub fn flatten(array: &PhpValue) -> PhpValue {
    fn walk(array: &PhpValue, out: &mut Vec<(Key, PhpValue)>) {
        for (k, v) in array.entries() {
            if v.is_array() {
                walk(&v, out);
            } else if !v.is_null() {
                match out.iter_mut().find(|(ok, _)| ok == k) {
                    Some(e) => e.1 = v.clone(),
                    None => out.push((k.clone(), v.clone())),
                }
            }
        }
    }
    let mut out = vec![];
    walk(array, &mut out);
    PhpValue::Array(out)
}
