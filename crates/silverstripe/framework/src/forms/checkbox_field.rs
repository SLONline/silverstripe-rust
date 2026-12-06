//! `SilverStripe\Forms\CheckboxField` – a single checkbox (value 1 or 0).

use super::form_field::{self, FormField, FormFieldTrait, FieldRc};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\CheckboxField`.
pub const CHECKBOX_FIELD: &str = "SilverStripe\\Forms\\CheckboxField";
const ANCESTRY: &[&str] = &[CHECKBOX_FIELD, form_field::FORM_FIELD];

/// `CheckboxField`: a single checkbox (value 1 or 0).
#[derive(Clone)]
pub struct CheckboxField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
}

impl CheckboxField {
    /// `CheckboxField::__construct($name, $title = null, $value = null)`; a non-null `value` goes through
    /// `setValue()` (stored as 1 or 0).
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> CheckboxField {
        let mut form_field = FormField::new(name, title);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_BOOLEAN.into());
        let mut f = CheckboxField { form_field };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

impl FormFieldTrait for CheckboxField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    /// CheckboxField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        let b = &self.form_field;
        let field = form_field::rc(super::checkbox_field_readonly::CheckboxFieldReadonly::new(&b.name, Some(b.title.clone()), b.value.clone()));
        field.borrow_mut().set_form(b.form.clone());
        field
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// CheckboxField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        self.form_field.value = PhpValue::Int(if value.truthy() { 1 } else { 0 });
    }
    /// CheckboxField::dataValue()
    fn data_value(&self) -> PhpValue {
        if self.form_field.value.truthy() { PhpValue::Int(1) } else { PhpValue::Null }
    }
    /// CheckboxField::getValue()
    fn get_value(&self) -> PhpValue {
        PhpValue::Int(if self.form_field.value.truthy() { 1 } else { 0 })
    }
    /// CheckboxField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = form_field::get_attributes(self);
        attributes.set("value", PhpValue::Int(1));
        if self.as_dyn().required() {
            attributes.remove("aria-required");
        }
        attributes.merge(&PhpValue::assoc(vec![
            ("checked", if self.get_value().truthy() { PhpValue::str("checked") } else { PhpValue::Null }),
            ("type", PhpValue::str("checkbox")),
        ]))
    }
}
