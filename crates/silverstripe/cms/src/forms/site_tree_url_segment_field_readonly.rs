//! `SilverStripe\CMS\Forms\SiteTreeURLSegmentField_Readonly` – the readonly SiteTreeURLSegmentField
//! (`$readonly = true`). It is a SiteTreeURLSegmentField with `readonly_class` set, so the field
//! keeps its type for downcasts.

use framework::forms::form_field::{self, FormFieldTrait};
use framework::forms::text_field::TEXT_FIELD;

use super::site_tree_url_segment_field::{SiteTreeURLSegmentField, CLASS as URL_SEGMENT_FIELD};

/// The PHP class name of SiteTreeURLSegmentField_Readonly.
pub const CLASS: &str = "SilverStripe\\CMS\\Forms\\SiteTreeURLSegmentField_Readonly";
/// The ancestry of the class, most specific first.
pub const ANCESTRY: &[&str] = &[CLASS, URL_SEGMENT_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// `SilverStripe\CMS\Forms\SiteTreeURLSegmentField_Readonly`
pub struct SiteTreeURLSegmentFieldReadonly;

impl SiteTreeURLSegmentFieldReadonly {
    /// SiteTreeURLSegmentField::performReadonlyTransformation(): a copy of the field as this class,
    /// keeping the URL parts
    pub fn from_field(field: &SiteTreeURLSegmentField) -> form_field::FieldRc {
        let mut copy = SiteTreeURLSegmentField::new(&field.base().name, None);
        copy.readonly_class = true;
        copy.text_field.form_field.readonly = true;
        let clone = form_field::casted_copy(field, form_field::rc(copy));
        {
            let mut b = clone.borrow_mut();
            b.set_readonly(true);
            if let Some(f) = b.downcast_mut::<SiteTreeURLSegmentField>() {
                f.help_text = field.help_text.clone();
                f.url_prefix = field.url_prefix.clone();
                f.url_suffix = field.url_suffix.clone();
                f.default_url = field.default_url.clone();
            }
        }
        clone
    }

    /// performReadonlyTransformation(): `clone $this`
    pub fn perform_readonly_transformation(field: &SiteTreeURLSegmentField) -> form_field::FieldRc {
        field.clone_field()
    }
}
