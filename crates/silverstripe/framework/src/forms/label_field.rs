//! `SilverStripe\Forms\LabelField` – a DatalessField that renders its title in a `<label>` (the `LabelField`
//! template); FieldHolder() and SmallFieldHolder() are Field().

use super::dataless_field::{self, DatalessField, DATALESS_FIELD};
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\LabelField`.
pub const LABEL_FIELD: &str = "SilverStripe\\Forms\\LabelField";
const ANCESTRY: &[&str] = &[LABEL_FIELD, DATALESS_FIELD, form_field::FORM_FIELD];

/// `LabelField`: a DatalessField that renders its title in a `<label>` (the `LabelField` template); FieldHolder() and
/// SmallFieldHolder() are Field().
#[derive(Clone)]
pub struct LabelField {
    /// The parent class part (`DatalessField`); PHP inheritance is modelled by embedding.
    pub dataless_field: DatalessField,
}

impl LabelField {
    /// LabelField::__construct($name, $title = null): with one argument it is the title, and the name is
    /// `'LabelField' . $title` (prefixed to avoid collisions)
    pub fn new(name: &str, title: Option<PhpValue>) -> LabelField {
        let (name, title) = match title {
            Some(t) if !t.is_null() => (name.to_string(), Some(t)),
            _ => (format!("LabelField{name}"), Some(PhpValue::str(name))),
        };
        let mut dataless_field = DatalessField::parent(&name, title);
        dataless_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        dataless_field.form_field.schema_component = Some("LabelField".into());
        LabelField { dataless_field }
    }
}

impl FormFieldTrait for LabelField {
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
    /// DatalessField::Type()
    fn type_(&self) -> Option<String> {
        dataless_field::type_()
    }
    /// DatalessField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        dataless_field::get_attributes(self)
    }
    /// DatalessField::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    /// DatalessField::SmallFieldHolder()
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
}

