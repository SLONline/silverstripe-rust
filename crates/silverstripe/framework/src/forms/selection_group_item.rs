//! `SilverStripe\Forms\SelectionGroup_Item` – one radio option of a SelectionGroup with the fields shown
//! when it is selected.

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::form::Form;
use super::form_field::{self, FieldRc, FormFieldTrait};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\SelectionGroup_Item`.
pub const SELECTION_GROUP_ITEM: &str = "SilverStripe\\Forms\\SelectionGroup_Item";
const ANCESTRY: &[&str] = &[SELECTION_GROUP_ITEM, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `SelectionGroup_Item`: one radio option of a SelectionGroup with the fields shown when it is selected.
#[derive(Clone)]
pub struct SelectionGroupItem {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
    /// SelectionGroup_Item::$value
    pub value: PhpValue,
    /// SelectionGroup_Item::$title
    pub title: PhpValue,
}

impl SelectionGroupItem {
    /// SelectionGroup_Item::__construct($value, $fields = null, $title = null)
    pub fn new(value: PhpValue, fields: Vec<FieldRc>, title: Option<PhpValue>) -> SelectionGroupItem {
        let composite_field = CompositeField::new(fields);
        let title = match title {
            Some(t) if t.truthy() => t,
            _ => value.clone(),
        };
        SelectionGroupItem { composite_field, value, title }
    }
}

impl FormFieldTrait for SelectionGroupItem {
    crate::form_field_boilerplate!(composite_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        composite_field::perform_readonly_transformation(self)
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        composite_field::perform_disabled_transformation(self)
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn after_construct(&self) -> fn(&FieldRc) {
        composite_field::after_construct
    }
    fn as_composite(&self) -> Option<&CompositeField> {
        Some(&self.composite_field)
    }
    fn as_composite_mut(&mut self) -> Option<&mut CompositeField> {
        Some(&mut self.composite_field)
    }
    fn get_name(&self) -> String {
        composite_field::get_name(self)
    }
    fn extra_class(&self) -> String {
        composite_field::extra_class(self)
    }
    fn get_attributes(&self) -> PhpValue {
        composite_field::get_attributes(self)
    }
    fn is_composite(&self) -> bool {
        true
    }
    fn has_data(&self) -> bool {
        false
    }
    /// SelectionGroup_Item::getTitle()
    fn title(&self) -> PhpValue {
        self.title.clone()
    }
    /// SelectionGroup_Item::setTitle()
    fn set_title(&mut self, title: PhpValue) {
        self.title = title;
    }
    /// SelectionGroup_Item::getValue()
    fn get_value(&self) -> PhpValue {
        self.value.clone()
    }
    /// SelectionGroup_Item::setValue()
    fn set_value(&mut self, value: PhpValue) {
        self.value = value;
    }
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        composite_field::set_form_children(&mut self.composite_field, form)
    }
    fn set_disabled(&mut self, disabled: bool) {
        composite_field::set_disabled(&mut self.composite_field, disabled)
    }
    fn set_readonly(&mut self, readonly: bool) {
        composite_field::set_readonly(&mut self.composite_field, readonly)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        composite_field::get_schema_data_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        composite_field::lookup(self, name, args, r)
    }
}
