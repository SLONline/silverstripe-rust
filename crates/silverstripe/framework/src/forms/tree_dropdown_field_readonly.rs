//! `SilverStripe\Forms\TreeDropdownField_Readonly` – the read-only TreeDropdownField: the schema of a
//! TreeDropdownField with `$readonly = true`, rendered as a LookupField of the selected record's title.

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::lookup_field::LookupField;
use super::tree_dropdown_field::{self, TreeDropdownField, TREE_DROPDOWN_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\TreeDropdownField_Readonly`.
pub const TREE_DROPDOWN_FIELD_READONLY: &str = "SilverStripe\\Forms\\TreeDropdownField_Readonly";
const ANCESTRY: &[&str] = &[TREE_DROPDOWN_FIELD_READONLY, TREE_DROPDOWN_FIELD, form_field::FORM_FIELD];

/// `TreeDropdownField_Readonly`: the read-only TreeDropdownField: the schema of a TreeDropdownField with `$readonly =
/// true`, rendered as a LookupField of the selected record's title.
#[derive(Clone)]
pub struct TreeDropdownFieldReadonly {
    /// The parent class part (`TreeDropdownField`); PHP inheritance is modelled by embedding.
    pub tree_dropdown_field: TreeDropdownField,
}

impl FormFieldTrait for TreeDropdownFieldReadonly {
    crate::form_field_boilerplate!(tree_dropdown_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// TreeDropdownField_Readonly::Field()
    fn field(&self, r: &Renderer, _props: Props) -> String {
        let t = &self.tree_dropdown_field;
        let value = t.form_field.value.clone();
        let title = if value.truthy() {
            t.source.object_for_key(&t.key_field, &t.title_field, &t.label_field, &value).map(|o| o.title).unwrap_or(PhpValue::str(""))
        } else {
            PhpValue::Null
        };
        let mut source = PhpValue::arr();
        source.set(&value.to_php_string(), title);
        let mut field = LookupField::new(&t.form_field.name, Some(self.title()), source, PhpValue::Null);
        field.set_value(value);
        field.set_form(t.form_field.form.clone());
        field.field(r, Props::default())
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        tree_dropdown_field::perform_readonly_transformation(self, &self.tree_dropdown_field)
    }
    fn extra_class(&self) -> String {
        tree_dropdown_field::extra_class(self, &self.tree_dropdown_field)
    }
    fn get_attributes(&self) -> PhpValue {
        tree_dropdown_field::get_attributes(self, &self.tree_dropdown_field)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        tree_dropdown_field::get_schema_state_defaults(self, &self.tree_dropdown_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        tree_dropdown_field::get_schema_data_defaults(self, &self.tree_dropdown_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        tree_dropdown_field::get_schema_validation(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        tree_dropdown_field::lookup(self, &self.tree_dropdown_field, name, args, r)
    }
}
