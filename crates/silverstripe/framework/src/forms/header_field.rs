//! `SilverStripe\Forms\HeaderField` – `<h2>` (or another level) inside a form.

use super::dataless_field::{self, DatalessField, DATALESS_FIELD};
use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\HeaderField`.
pub const HEADER_FIELD: &str = "SilverStripe\\Forms\\HeaderField";
const ANCESTRY: &[&str] = &[HEADER_FIELD, DATALESS_FIELD, form_field::FORM_FIELD];

/// `HeaderField`: `<h2>` (or another level) inside a form.
#[derive(Clone)]
pub struct HeaderField {
    /// The parent class part (`DatalessField`); PHP inheritance is modelled by embedding.
    pub dataless_field: DatalessField,
    /// `$headingLevel`: the level of the `<h1>` … `<h6>` tag (default 2).
    pub heading_level: i64,
}

impl HeaderField {
    /// HeaderField::__construct($name, $title = null, $headingLevel = 2)
    pub fn new(name: &str, title: Option<PhpValue>, heading_level: i64) -> HeaderField {
        let mut dataless_field = DatalessField::parent(name, title);
        dataless_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        dataless_field.form_field.schema_component = Some("HeaderField".into());
        HeaderField { dataless_field, heading_level }
    }
}

impl FormFieldTrait for HeaderField {
    crate::form_field_boilerplate!(dataless_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn has_data(&self) -> bool {
        false
    }
    /// HeaderField::Type()
    fn type_(&self) -> Option<String> {
        None
    }
    /// HeaderField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        dataless_field::get_attributes(self).merge(&PhpValue::assoc(vec![
            ("id", PhpValue::Str(self.id())),
            ("class", PhpValue::Str(self.extra_class())),
            ("type", PhpValue::Null),
            ("name", PhpValue::Null),
        ]))
    }
    /// DatalessField::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    /// HeaderField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut state = form_field::get_schema_state_defaults(self);
        state.get_mut("data").unwrap().set("title", self.title());
        state
    }
    /// HeaderField::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut data = form_field::get_schema_data_defaults(self);
        data.get_mut("data").unwrap().set("headingLevel", PhpValue::Int(self.heading_level));
        data
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "headinglevel" | "getheadinglevel" => Some(Value::Int(self.heading_level)),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}

#[allow(unused)]
fn _unused(_: &FormField) {}
