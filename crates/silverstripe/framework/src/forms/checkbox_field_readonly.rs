//! `SilverStripe\Forms\CheckboxField_Readonly` – a checkbox shown as "Yes" / "No".

use super::form_field::{self, FieldRc, FormFieldTrait};
use super::readonly_field::{self, ReadonlyField, READONLY_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\CheckboxField_Readonly`.
pub const CHECKBOX_FIELD_READONLY: &str = "SilverStripe\\Forms\\CheckboxField_Readonly";
const ANCESTRY: &[&str] = &[CHECKBOX_FIELD_READONLY, READONLY_FIELD, form_field::FORM_FIELD];

/// `CheckboxField_Readonly`: a checkbox shown as "Yes" / "No".
#[derive(Clone)]
pub struct CheckboxFieldReadonly {
    /// The parent class part (`ReadonlyField`); PHP inheritance is modelled by embedding.
    pub readonly_field: ReadonlyField,
}

impl CheckboxFieldReadonly {
    /// `CheckboxField_Readonly::__construct($name, $title = null, $value = null)`.
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> CheckboxFieldReadonly {
        let mut f = CheckboxFieldReadonly { readonly_field: ReadonlyField::parent(name, title) };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// CheckboxField_Readonly::getFormattedValue()
    fn formatted(&self, r: Option<&Renderer>) -> PhpValue {
        let (key, default) = if self.readonly_field.form_field.value.truthy() {
            ("SilverStripe\\Forms\\CheckboxField.YESANSWER", "Yes")
        } else {
            ("SilverStripe\\Forms\\CheckboxField.NOANSWER", "No")
        };
        PhpValue::Str(r.map(|r| r.engine.i18n.t(key, default, &[])).unwrap_or_else(|| default.into()))
    }
}

impl FormFieldTrait for CheckboxFieldReadonly {
    crate::form_field_boilerplate!(readonly_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }
    fn get_formatted_value(&self) -> PhpValue {
        self.formatted(None)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        readonly_field::get_schema_state_defaults(self)
    }
    /// getValueCast() = Text
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        readonly_field::lookup(self, &self.readonly_field, name, args, r, self.formatted(Some(r)), false)
    }
}
