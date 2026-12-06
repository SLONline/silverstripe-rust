//! `SilverStripe\Forms\HTMLReadonlyField` – read-only HTML content.

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::readonly_field::{self, ReadonlyField, READONLY_FIELD};
use crate::core::convert::htmlentities_compat;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\HTMLReadonlyField`.
pub const HTML_READONLY_FIELD: &str = "SilverStripe\\Forms\\HTMLReadonlyField";
const ANCESTRY: &[&str] = &[HTML_READONLY_FIELD, READONLY_FIELD, form_field::FORM_FIELD];

/// `HTMLReadonlyField`: read-only HTML content.
#[derive(Clone)]
pub struct HTMLReadonlyField {
    /// The parent class part (`ReadonlyField`); PHP inheritance is modelled by embedding.
    pub readonly_field: ReadonlyField,
}

impl HTMLReadonlyField {
    /// `HTMLReadonlyField::__construct($name, $title = null, $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> HTMLReadonlyField {
        let mut f = HTMLReadonlyField { readonly_field: HTMLReadonlyField::parent(name, title) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// the HTMLReadonlyField part of a subclass
    pub fn parent(name: &str, title: Option<PhpValue>) -> ReadonlyField {
        let mut rf = ReadonlyField::parent(name, title);
        rf.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        rf.form_field.schema_component = Some("HtmlReadonlyField".into());
        rf
    }
}

/// HTMLReadonlyField::Field(): renderWith(getTemplates()) without the customised properties
pub fn field(this: &dyn FormFieldTrait, r: &Renderer) -> String {
    let t = form_field::templates(this, this.base().template.as_deref(), "");
    form_field::render_with(this, r, &t, Props::new())
}

/// template lookups: FormattedValue and FormattedValueEntities are HTML
pub fn lookup(this: &dyn FormFieldTrait, rf: &ReadonlyField, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let formatted = readonly_field::get_formatted_value(this, Some(r));
    match name {
        "formattedvalueentities" | "getformattedvalueentities" => Some(Value::html(htmlentities_compat(&formatted.to_php_string()))),
        _ => readonly_field::lookup(this, rf, name, args, r, formatted, true),
    }
}

impl FormFieldTrait for HTMLReadonlyField {
    crate::form_field_boilerplate!(readonly_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field(&self, r: &Renderer, _props: Props) -> String {
        field(self, r)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }
    fn get_formatted_value(&self) -> PhpValue {
        readonly_field::get_formatted_value(self, None)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        readonly_field::get_schema_state_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, &self.readonly_field, name, args, r)
    }
}
