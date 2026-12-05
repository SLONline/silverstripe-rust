//! `SilverStripe\Forms\ReadonlyTransformation` – FormTransformation::transform() calls
//! `$field->performReadonlyTransformation()`.

use super::form_transformation::{FormTransformation, FORM_TRANSFORMATION};

pub const READONLY_TRANSFORMATION: &str = "SilverStripe\\Forms\\ReadonlyTransformation";

pub struct ReadonlyTransformation;

impl FormTransformation for ReadonlyTransformation {
    fn class_ancestry(&self) -> &'static [&'static str] {
        &[READONLY_TRANSFORMATION, FORM_TRANSFORMATION]
    }
}
