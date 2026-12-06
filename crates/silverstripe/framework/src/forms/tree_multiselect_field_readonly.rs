//! `SilverStripe\Forms\TreeMultiselectField_Readonly` – the read-only TreeMultiselectField: the schema of a
//! TreeMultiselectField with `$readonly = true`, rendered as the titles in a ReadonlyField and the IDs in a
//! HiddenField.

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::hidden_field::HiddenField;
use super::readonly_field::ReadonlyField;
use super::tree_dropdown_field::{self, TREE_DROPDOWN_FIELD};
use super::tree_multiselect_field::{self, TreeMultiselectField, TREE_MULTISELECT_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\TreeMultiselectField_Readonly`.
pub const TREE_MULTISELECT_FIELD_READONLY: &str = "SilverStripe\\Forms\\TreeMultiselectField_Readonly";
const ANCESTRY: &[&str] = &[TREE_MULTISELECT_FIELD_READONLY, TREE_MULTISELECT_FIELD, TREE_DROPDOWN_FIELD, form_field::FORM_FIELD];

/// `TreeMultiselectField_Readonly`: the read-only TreeMultiselectField: the schema of a TreeMultiselectField with
/// `$readonly = true`, rendered as the titles in a ReadonlyField and the IDs in a HiddenField.
#[derive(Clone)]
pub struct TreeMultiselectFieldReadonly {
    /// The parent class part (`TreeMultiselectField`); PHP inheritance is modelled by embedding.
    pub tree_multiselect_field: TreeMultiselectField,
}

impl FormFieldTrait for TreeMultiselectFieldReadonly {
    crate::form_field_boilerplate!(tree_multiselect_field.tree_dropdown_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// TreeMultiselectField_Readonly::Field()
    fn field(&self, r: &Renderer, _props: Props) -> String {
        let t = &self.tree_multiselect_field;
        let items = t.get_items();
        let title_list = items.iter().map(|i| i.title.to_php_string()).collect::<Vec<_>>().join(", ");
        let ids = items.iter().map(|i| i.id.to_string()).collect::<Vec<_>>().join(",");
        let name = &t.tree_dropdown_field.form_field.name;
        let mut field = ReadonlyField::new(&format!("{name}_ReadonlyValue"), Some(self.title()), PhpValue::Null);
        field.set_value(PhpValue::Str(title_list));
        field.set_form(t.tree_dropdown_field.form_field.form.clone());
        let mut value_field = HiddenField::new(name, None, PhpValue::Null);
        value_field.set_value(PhpValue::Str(ids));
        value_field.set_form(t.tree_dropdown_field.form_field.form.clone());
        field.field(r, Props::default()) + &value_field.field(r, Props::default())
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        tree_multiselect_field::perform_readonly_transformation(self, &self.tree_multiselect_field)
    }
    fn extra_class(&self) -> String {
        tree_dropdown_field::extra_class(self, &self.tree_multiselect_field.tree_dropdown_field)
    }
    fn get_attributes(&self) -> PhpValue {
        tree_dropdown_field::get_attributes(self, &self.tree_multiselect_field.tree_dropdown_field)
    }
    fn data_value(&self) -> PhpValue {
        tree_multiselect_field::data_value(&self.tree_multiselect_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        tree_multiselect_field::get_schema_data_defaults(self, &self.tree_multiselect_field)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        tree_multiselect_field::get_schema_state_defaults(self, &self.tree_multiselect_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        tree_dropdown_field::get_schema_validation(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        tree_dropdown_field::lookup(self, &self.tree_multiselect_field.tree_dropdown_field, name, args, r)
    }
}
