//! `SilverStripe\Forms\SearchableLookupField` – the read-only version of a SearchableDropdownField /
//! SearchableMultiDropdownField: a LookupField whose source is only the selected records of the source list.
//!
//! The framework forms have no ORM access: the source DataList goes through [`SearchableDropdownSource`].

use std::rc::Rc;

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::lookup_field::{LookupField, LOOKUP_FIELD};
use super::multi_select_field::{MultiSelect, MultiSelectField, MULTI_SELECT_FIELD};
use super::select_field::SELECT_FIELD;
use super::searchable_multi_dropdown_field::SearchableDropdownSource;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;

/// PHP class name `SilverStripe\Forms\SearchableLookupField`.
pub const SEARCHABLE_LOOKUP_FIELD: &str = "SilverStripe\\Forms\\SearchableLookupField";
const ANCESTRY: &[&str] = &[SEARCHABLE_LOOKUP_FIELD, LOOKUP_FIELD, MULTI_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `SearchableLookupField`: the read-only version of a SearchableDropdownField / SearchableMultiDropdownField: a
/// LookupField whose source is only the selected records of the source list.
#[derive(Clone)]
pub struct SearchableLookupField {
    /// The parent class part (`LookupField`); PHP inheritance is modelled by embedding.
    pub lookup_field: LookupField,
    /// `$sourceList` (null when the source is not a DataList)
    source_list: Option<Rc<dyn SearchableDropdownSource>>,
}

impl SearchableLookupField {
    /// A SearchableLookupField without source list (set it with `set_source()`).
    pub fn new(name: &str, title: Option<PhpValue>) -> SearchableLookupField {
        SearchableLookupField { lookup_field: LookupField::new(name, title, PhpValue::arr(), PhpValue::Null), source_list: None }
    }

    /// SearchableLookupField::setSource()
    pub fn set_source(&mut self, source: Option<Rc<dyn SearchableDropdownSource>>) {
        self.source_list = source;
        self.sync_source();
    }

    /// SearchableLookupField::getSource(): `getListMap()` of the selected records (`filterAny(['ID' => $values])`)
    pub fn get_source(&self) -> PhpValue {
        let values: Vec<i64> = self.get_value_array().iter().map(PhpValue::to_int).collect();
        let mut map = PhpValue::arr();
        if let (false, Some(list)) = (values.is_empty(), &self.source_list) {
            // SelectField::getListMap(): `$source->map()` (ID => Title)
            for (id, label) in list.by_ids(&values, "Title") {
                map.set(&id.to_string(), label);
            }
        }
        map
    }

    /// the LookupField reads the source as an array: kept in step with the value
    fn sync_source(&mut self) {
        self.lookup_field.multi_select_field.select_field.source = self.get_source();
    }
}

impl MultiSelect for SearchableLookupField {
    fn multi_select(&self) -> &MultiSelectField {
        &self.lookup_field.multi_select_field
    }
    fn multi_select_mut(&mut self) -> &mut MultiSelectField {
        &mut self.lookup_field.multi_select_field
    }
}

impl FormFieldTrait for SearchableLookupField {
    crate::form_field_boilerplate!(lookup_field.multi_select_field.select_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn set_value(&mut self, value: PhpValue) {
        self.lookup_field.set_value(value);
        self.sync_source();
    }
    fn field(&self, r: &Renderer, props: Props) -> String {
        self.lookup_field.field(r, props)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    fn type_(&self) -> Option<String> {
        self.lookup_field.type_()
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        super::select_field::get_schema_state_defaults(self, &self.lookup_field.multi_select_field.select_field)
    }
    fn get_attributes(&self) -> PhpValue {
        super::select_field::get_attributes(self)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        super::multi_select_field::get_value_for_validation(self)
    }
}
