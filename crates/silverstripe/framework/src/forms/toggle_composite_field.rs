//! `SilverStripe\Forms\ToggleCompositeField` – a CompositeField whose children can be shown or hidden
//! by clicking its title.

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::form::Form;
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\ToggleCompositeField`.
pub const TOGGLE_COMPOSITE_FIELD: &str = "SilverStripe\\Forms\\ToggleCompositeField";
const ANCESTRY: &[&str] = &[TOGGLE_COMPOSITE_FIELD, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `ToggleCompositeField`: a CompositeField whose children can be shown or hidden by clicking its title.
#[derive(Clone)]
pub struct ToggleCompositeField {
    /// The parent class part (`CompositeField`); PHP inheritance is modelled by embedding.
    pub composite_field: CompositeField,
    /// `$startClosed`: the children are hidden at first (default true).
    pub start_closed: bool,
    /// `$headingLevel`: the level of the title heading (default 3).
    pub heading_level: i64,
}

impl ToggleCompositeField {
    /// ToggleCompositeField::__construct($name, $title, $children)
    pub fn new(name: &str, title: &str, children: Vec<FieldRc>) -> ToggleCompositeField {
        let mut composite_field = CompositeField::new(children);
        composite_field.form_field.name = name.to_string();
        composite_field.form_field.title = PhpValue::str(title);
        ToggleCompositeField { composite_field, start_closed: true, heading_level: 3 }
    }

    /// `ToggleCompositeField::getStartClosed()`.
    pub fn get_start_closed(&self) -> bool {
        self.start_closed
    }

    /// `ToggleCompositeField::setStartClosed()`.
    pub fn set_start_closed(&mut self, start_closed: bool) {
        self.start_closed = start_closed;
    }

    /// `ToggleCompositeField::getHeadingLevel()`.
    pub fn get_heading_level(&self) -> i64 {
        self.heading_level
    }

    /// `ToggleCompositeField::setHeadingLevel()`.
    pub fn set_heading_level(&mut self, heading_level: i64) {
        self.heading_level = heading_level;
    }
}

impl FormFieldTrait for ToggleCompositeField {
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
    /// ToggleCompositeField::getAttributes(): only the id and the classes (with the toggle state) replace
    /// the field's own attributes
    fn get_attributes(&self) -> PhpValue {
        let mut class = self.extra_class();
        class.push_str(if self.get_start_closed() { " ss-toggle ss-toggle-start-closed" } else { " ss-toggle" });
        self.composite_field.form_field.attributes.merge(&PhpValue::assoc(vec![("id", PhpValue::Str(self.id())), ("class", PhpValue::Str(class))]))
    }
    /// ToggleCompositeField::FieldHolder(): renderWith($this->getTemplates())
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        let t = form_field::templates(self, self.base().template.as_deref(), "");
        form_field::render_with(self, r, &t, props)
    }
    fn is_composite(&self) -> bool {
        true
    }
    fn has_data(&self) -> bool {
        false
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
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::Null
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        composite_field::get_schema_data_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "startclosed" | "getstartclosed" => Value::Bool(self.start_closed),
            "headinglevel" | "getheadinglevel" => Value::Int(self.heading_level),
            _ => return composite_field::lookup(self, name, args, r),
        })
    }
}
