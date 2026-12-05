//! `SilverStripe\Forms\DisabledTransformation` – `$field->performDisabledTransformation()`.

use super::form_field::FieldRc;
use super::form_transformation::{FormTransformation, FORM_TRANSFORMATION};

pub const DISABLED_TRANSFORMATION: &str = "SilverStripe\\Forms\\DisabledTransformation";

pub struct DisabledTransformation;

impl FormTransformation for DisabledTransformation {
    fn class_ancestry(&self) -> &'static [&'static str] {
        &[DISABLED_TRANSFORMATION, FORM_TRANSFORMATION]
    }
    /// DisabledTransformation::transform()
    fn transform(&self, field: &FieldRc) -> FieldRc {
        field.borrow().perform_disabled_transformation()
    }
}
