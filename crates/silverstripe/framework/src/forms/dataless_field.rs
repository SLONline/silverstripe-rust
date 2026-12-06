//! `SilverStripe\Forms\DatalessField` – abstract field without data (headers, literals).

use super::form_field::{self, FormField, FormFieldTrait};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\DatalessField`.
pub const DATALESS_FIELD: &str = "SilverStripe\\Forms\\DatalessField";

/// `DatalessField`: abstract field without data (headers, literals).
#[derive(Clone)]
pub struct DatalessField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$allowHTML`: whether the title/content may contain HTML.
    pub allow_html: bool,
}

impl DatalessField {
    /// The DatalessField part of a subclass (PHP `parent::__construct($name, $title)`).
    pub fn parent(name: &str, title: Option<PhpValue>) -> DatalessField {
        DatalessField { form_field: FormField::new(name, title), allow_html: false }
    }
}

/// DatalessField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait) -> PhpValue {
    form_field::get_attributes(this).merge(&PhpValue::assoc(vec![("type", PhpValue::str("hidden"))]))
}

/// DatalessField::Type()
pub fn type_() -> Option<String> {
    Some("readonly".into())
}
