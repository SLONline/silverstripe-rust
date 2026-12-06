//! `SilverStripe\Forms\HiddenField` – `<input type="hidden">`, rendered without a holder.

use super::form_field::{self, FormField, FormFieldTrait, Props, FieldRc};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\HiddenField`.
pub const HIDDEN_FIELD: &str = "SilverStripe\\Forms\\HiddenField";
const ANCESTRY: &[&str] = &[HIDDEN_FIELD, form_field::FORM_FIELD];

/// `HiddenField`: `<input type="hidden">`, rendered without a holder.
#[derive(Clone)]
pub struct HiddenField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
}

impl HiddenField {
    /// `HiddenField::__construct($name, $title = null, $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> HiddenField {
        let mut form_field = FormField::new(name, title);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_HIDDEN.into());
        form_field.input_type = "hidden".into();
        let mut f = HiddenField { form_field };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

impl FormFieldTrait for HiddenField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// HiddenField::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    /// HiddenField::SmallFieldHolder()
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field_holder(r, props)
    }
    fn is_hidden_field(&self) -> bool {
        true
    }
}
