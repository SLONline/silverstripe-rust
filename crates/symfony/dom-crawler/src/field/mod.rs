//! `Symfony\Component\DomCrawler\Field` – the fields of a form

pub mod choice_form_field;
pub mod file_form_field;
pub mod form_field;
pub mod input_form_field;
pub mod textarea_form_field;

pub use form_field::{FieldValue, FormField, Kind, SetValue};
