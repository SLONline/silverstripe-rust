//! `SilverStripe\Forms\DisabledTransformation` – `$field->performDisabledTransformation()`.

use super::form_field::FieldRc;
use super::form_transformation::{FormTransformation, FORM_TRANSFORMATION};

/// PHP class name `SilverStripe\Forms\DisabledTransformation`.
pub const DISABLED_TRANSFORMATION: &str = "SilverStripe\\Forms\\DisabledTransformation";

/// `DisabledTransformation`: transforms a field with `$field->performDisabledTransformation()`.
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
