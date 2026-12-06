//! `SilverStripe\Forms\HTMLEditor\HTMLEditorField_Readonly` – the read-only HTMLEditorField.

use crate::forms::form_field::{self, FieldRc, FormFieldTrait, Props};
use crate::forms::html_readonly_field::{self, HTMLReadonlyField, HTML_READONLY_FIELD};
use crate::forms::readonly_field::{self, ReadonlyField, READONLY_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name (`SilverStripe\Forms\HTMLEditor\HTMLEditorField_Readonly`).
pub const HTML_EDITOR_FIELD_READONLY: &str = "SilverStripe\\Forms\\HTMLEditor\\HTMLEditorField_Readonly";
const ANCESTRY: &[&str] = &[HTML_EDITOR_FIELD_READONLY, HTML_READONLY_FIELD, READONLY_FIELD, form_field::FORM_FIELD];

#[derive(Clone)]
/// `HTMLEditorField_Readonly`: the read-only HTMLEditorField (an HTMLReadonlyField).
pub struct HTMLEditorFieldReadonly {
    /// The parent ReadonlyField (built as an HTMLReadonlyField).
    pub readonly_field: ReadonlyField,
}

impl HTMLEditorFieldReadonly {
    /// `HTMLEditorField_Readonly::__construct($name)`.
    pub fn new(name: &str) -> HTMLEditorFieldReadonly {
        HTMLEditorFieldReadonly { readonly_field: HTMLReadonlyField::parent(name, None) }
    }
}

impl HTMLEditorFieldReadonly {
    /// FormField::saveInto(): `$record->setCastedField($name, $this->dataValue())`, not sanitised. A readonly
    /// field cannot submit a value, so FieldList::saveableFields() and Form::saveInto() leave it out.
    pub fn save_into(&self) -> PhpValue {
        self.data_value()
    }
}

impl FormFieldTrait for HTMLEditorFieldReadonly {
    crate::form_field_boilerplate!(readonly_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field(&self, r: &Renderer, _props: Props) -> String {
        html_readonly_field::field(self, r)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    /// HTMLEditorField_Readonly::Type()
    fn type_(&self) -> Option<String> {
        Some("htmleditorfield readonly".into())
    }
    fn get_formatted_value(&self) -> PhpValue {
        readonly_field::get_formatted_value(self, None)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        readonly_field::get_schema_state_defaults(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        html_readonly_field::lookup(self, &self.readonly_field, name, args, r)
    }
}
