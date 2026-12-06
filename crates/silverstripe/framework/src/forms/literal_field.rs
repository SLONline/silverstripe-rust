//! `SilverStripe\Forms\LiteralField` – raw HTML content in a field list.

use super::dataless_field::{self, DatalessField, DATALESS_FIELD};
use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\LiteralField`.
pub const LITERAL_FIELD: &str = "SilverStripe\\Forms\\LiteralField";
const ANCESTRY: &[&str] = &[LITERAL_FIELD, DATALESS_FIELD, form_field::FORM_FIELD];

/// `LiteralField`: raw HTML content in a field list.
#[derive(Clone)]
pub struct LiteralField {
    /// The parent class part (`DatalessField`); PHP inheritance is modelled by embedding.
    pub dataless_field: DatalessField,
    /// `$content`: the raw HTML shown by the field.
    pub content: String,
    /// the content is `null` (FieldHolder() returns null: the schema state value is null)
    pub null_content: bool,
}

impl LiteralField {
    /// LiteralField::__construct($name, $content)
    pub fn new(name: &str, content: &str) -> LiteralField {
        let mut dataless_field = DatalessField::parent(name, None);
        dataless_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        dataless_field.form_field.schema_component = Some("LiteralField".into());
        LiteralField { dataless_field, content: content.into(), null_content: false }
    }

    /// LiteralField::__construct($name, null)
    pub fn new_null(name: &str) -> LiteralField {
        LiteralField { null_content: true, ..LiteralField::new(name, "") }
    }
}

impl FormFieldTrait for LiteralField {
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
    fn type_(&self) -> Option<String> {
        dataless_field::type_()
    }
    fn get_attributes(&self) -> PhpValue {
        dataless_field::get_attributes(self)
    }
    /// LiteralField::FieldHolder()
    fn field_holder(&self, _r: &Renderer, _props: Props) -> String {
        self.content.clone()
    }
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    /// LiteralField::Field()
    fn field(&self, r: &Renderer, props: Props) -> String {
        self.field_holder(r, props)
    }
    /// LiteralField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        self.null_content = value.is_null();
        self.content = value.to_php_string();
    }
    /// LiteralField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut state = form_field::get_schema_state_defaults(self);
        state.set("value", if self.null_content { PhpValue::Null } else { PhpValue::str(self.content.as_str()) });
        state
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "content" | "getcontent" => Some(Value::html(self.content.as_str())),
            // casting FormattedValue => HTMLFragment
            "formattedvalue" | "getformattedvalue" => Some(Value::html(self.get_formatted_value().to_php_string())),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}

#[allow(unused)]
fn _unused(_: &FormField) {}
