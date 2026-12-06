//! `SilverStripe\Forms\FormTransformation` – transforms a field into another one (FormField::transform()).

use super::form_field::FieldRc;

/// `FormTransformation::class`.
pub const FORM_TRANSFORMATION: &str = "SilverStripe\\Forms\\FormTransformation";

/// `SilverStripe\Forms\FormTransformation`: a transformation applied to fields by `FormField::transform()`.
pub trait FormTransformation {
    /// `ClassInfo::ancestry($this)` reversed (the transformation's class first)
    fn class_ancestry(&self) -> &'static [&'static str] {
        &[FORM_TRANSFORMATION]
    }

    /// `$this->transform<FieldClass>($field)` of a transformation that has that method (the short class name)
    fn transform_field_class(&self, _field_class: &str, _field: &FieldRc) -> Option<FieldRc> {
        None
    }

    /// FormTransformation::transform($field): the transformation's classes and the field's classes side by
    /// side, the first of `$field->perform<Transformation>($this)` or `$this->transform<FieldClass>($field)`.
    /// The fields have performReadonlyTransformation() and performDisabledTransformation().
    fn transform(&self, field: &FieldRc) -> FieldRc {
        let trans_names = self.class_ancestry();
        let field_classes = field.borrow().class_ancestry();
        for i in 0..trans_names.len().max(field_classes.len()) {
            if let Some(class) = trans_names.get(i) {
                match short_name(class) {
                    "ReadonlyTransformation" => return field.borrow().perform_readonly_transformation(),
                    "DisabledTransformation" => return field.borrow().perform_disabled_transformation(),
                    _ => {}
                }
            }
            if let Some(class) = field_classes.get(i) {
                if let Some(f) = self.transform_field_class(short_name(class), field) {
                    return f;
                }
            }
        }
        let field_class = field_classes.first().copied().unwrap_or("");
        panic!("FormTransformation:: Can't perform '{}' on '{field_class}'", trans_names[0]);
    }
}

/// ClassInfo::shortName()
fn short_name(class: &str) -> &str {
    class.rsplit('\\').next().unwrap_or(class)
}

/// `new FormTransformation()`
pub struct BaseFormTransformation;

impl FormTransformation for BaseFormTransformation {}
