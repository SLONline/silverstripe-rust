//! `SilverStripe\Security\PermissionCheckboxSetField_Readonly` – the field with `$readonly = true`
//! (saveInto() does nothing).

use super::permission_checkbox_set_field::{self, PermissionCheckboxSetField};
use crate::forms::form_field::{self, FieldRc, FormFieldTrait, Props};
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Security\PermissionCheckboxSetField_Readonly`.
pub const CLASS: &str = "SilverStripe\\Security\\PermissionCheckboxSetField_Readonly";
const ANCESTRY: &[&str] = &[CLASS, permission_checkbox_set_field::CLASS, form_field::FORM_FIELD];

#[derive(Clone)]
/// `PermissionCheckboxSetField_Readonly`: the read-only variant.
pub struct PermissionCheckboxSetFieldReadonly {
    /// The wrapped field (marked read-only).
    pub parent: PermissionCheckboxSetField,
}

impl PermissionCheckboxSetFieldReadonly {
    /// Wraps a field and marks it read-only.
    pub fn new(mut parent: PermissionCheckboxSetField) -> PermissionCheckboxSetFieldReadonly {
        parent.form_field.readonly = true;
        PermissionCheckboxSetFieldReadonly { parent }
    }
}

impl FormFieldTrait for PermissionCheckboxSetFieldReadonly {
    crate::form_field_boilerplate!(parent.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field(&self, _r: &Renderer, _props: Props) -> String {
        permission_checkbox_set_field::field(self, &self.parent)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        permission_checkbox_set_field::perform_readonly_transformation(&self.parent)
    }
}
