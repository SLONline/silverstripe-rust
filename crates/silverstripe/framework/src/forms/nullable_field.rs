//! `SilverStripe\Forms\NullableField` – wraps a field with an "Is Null" checkbox (`<name>_IsNull`): a checked
//! checkbox in the form data sets the value to null.

use super::checkbox_field::CheckboxField;
use super::checkbox_field_readonly::CheckboxFieldReadonly;
use super::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\NullableField`.
pub const NULLABLE_FIELD: &str = "SilverStripe\\Forms\\NullableField";
const ANCESTRY: &[&str] = &[NULLABLE_FIELD, form_field::FORM_FIELD];

/// `NullableField`: wraps a field with an "Is Null" checkbox (`<name>_IsNull`): a checked checkbox in the form data
/// sets the value to null.
#[derive(Clone)]
pub struct NullableField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$valueField` (the same object in a clone, as in PHP)
    pub value_field: FieldRc,
    /// `$isNullLabel`: the label of the "Is Null" checkbox.
    pub is_null_label: PhpValue,
}

impl NullableField {
    /// NullableField::__construct(FormField $valueField, $isNullLabel = null)
    pub fn new(value_field: FieldRc, is_null_label: Option<PhpValue>, t: &Translator) -> NullableField {
        let is_null_label = match is_null_label {
            Some(l) if !l.is_null() => l,
            _ => PhpValue::Str(t.t(&format!("{NULLABLE_FIELD}.IsNullLabel"), "Is Null", &[])),
        };
        let (name, title, value, form, right_title, readonly) = {
            let v = value_field.borrow();
            (v.get_name(), v.title(), v.get_value(), v.base().form.clone(), v.base().right_title.clone(), v.is_readonly())
        };
        let mut f = NullableField { form_field: FormField::new(&name, Some(title)), value_field, is_null_label };
        f.set_value(value);
        f.set_form(form);
        f.form_field.right_title = right_title;
        f.set_readonly(readonly);
        f
    }

    /// NullableField::getIsNullId()
    pub fn get_is_null_id(&self) -> String {
        format!("{}_IsNull", self.get_name())
    }
}

impl FormFieldTrait for NullableField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// NullableField::Field(): the value field, the checkbox (a readonly one for a readonly field) and the label
    fn field(&self, r: &Renderer, _props: Props) -> String {
        let is_null = PhpValue::Bool(self.data_value().is_null());
        let checkbox = if self.is_readonly() {
            form_field::rc(CheckboxFieldReadonly::new(&self.get_is_null_id(), None, PhpValue::Null))
        } else {
            form_field::rc(CheckboxField::new(&self.get_is_null_id(), None, PhpValue::Null))
        };
        checkbox.borrow_mut().set_value(is_null);
        let checkbox = checkbox.borrow().field(r, Default::default());
        let value_field = self.value_field.borrow().field(r, Default::default());
        format!("{value_field} {checkbox}&nbsp;<span>{}</span>", self.is_null_label.to_php_string())
    }
    fn set_value(&mut self, value: PhpValue) {
        self.set_value_with_data(value, &PhpValue::Null)
    }
    /// NullableField::setValue($value, $data)
    fn set_value_with_data(&mut self, value: PhpValue, data: &PhpValue) {
        let id = self.get_is_null_id();
        let value = if data.is_array() && data.get(&id).is_some_and(PhpValue::truthy) { PhpValue::Null } else { value };
        self.value_field.borrow_mut().set_value(value.clone());
        self.form_field.value = value;
    }
    /// FormField::setSubmittedValue($value, $data): a blank string is null
    fn set_submitted_value_with_data(&mut self, value: PhpValue, data: &PhpValue) {
        let value = if value == PhpValue::str("") { PhpValue::Null } else { value };
        self.set_value_with_data(value, data)
    }
    /// NullableField::setName()
    fn set_name(&mut self, name: &str) {
        self.value_field.borrow_mut().set_name(name);
        self.form_field.name = name.into();
    }
}
