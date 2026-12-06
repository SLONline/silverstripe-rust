//! `SilverStripe\Forms\PrintableTransformation` – a ReadonlyTransformation that turns a TabSet into a
//! PrintableTransformation_TabSet (every tab under a heading, for printing).

use super::form_field::FieldRc;
use super::form_transformation::{FormTransformation, FORM_TRANSFORMATION};
use super::readonly_transformation::READONLY_TRANSFORMATION;
use super::tab_set::TabSet;

/// PHP class name `SilverStripe\Forms\PrintableTransformation`.
pub const PRINTABLE_TRANSFORMATION: &str = "SilverStripe\\Forms\\PrintableTransformation";

/// `PrintableTransformation`: a ReadonlyTransformation that turns a TabSet into a PrintableTransformation_TabSet
/// (every tab under a heading, for printing).
pub struct PrintableTransformation;

fn transform_field(field: &FieldRc) -> FieldRc {
    PrintableTransformation.transform(field)
}

impl PrintableTransformation {
    /// transformTabSet($field)
    pub fn transform_tab_set(&self, field: &FieldRc) -> FieldRc {
        let (tabs, title, tab_set) = {
            let f = field.borrow();
            let t = f.downcast_ref::<TabSet>().expect("transformTabSet() of a TabSet");
            (t.tabs(), f.title(), t.tab_set.clone())
        };
        let mut transformed = TabSet::printable(tabs.transform(transform_field));
        // $transformedField->Title = $field->Title(); $transformedField->TabSet = $field->TabSet
        transformed.composite_field.form_field.title = title;
        transformed.tab_set = tab_set;
        super::form_field::rc(transformed)
    }
}

impl FormTransformation for PrintableTransformation {
    fn class_ancestry(&self) -> &'static [&'static str] {
        &[PRINTABLE_TRANSFORMATION, READONLY_TRANSFORMATION, FORM_TRANSFORMATION]
    }

    fn transform_field_class(&self, field_class: &str, field: &FieldRc) -> Option<FieldRc> {
        (field_class == "TabSet").then(|| self.transform_tab_set(field))
    }
}
