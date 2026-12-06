//! `SilverStripe\Forms\MultiSelectField` – abstract select field with several values.
//!
//! Not ported: loadFrom()/saveInto() with a record (relations, DBMultiEnum) – they come with the ORM.

use super::form_field::{self, FormFieldTrait};
use super::select_field::{self, SelectField};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\MultiSelectField`.
pub const MULTI_SELECT_FIELD: &str = "SilverStripe\\Forms\\MultiSelectField";

/// `MultiSelectField`: abstract select field with several values.
#[derive(Clone)]
pub struct MultiSelectField {
    /// The parent class part (`SelectField`); PHP inheritance is modelled by embedding.
    pub select_field: SelectField,
    /// `$defaultItems`: values that are always checked and cannot be unchecked.
    pub default_items: Vec<PhpValue>,
}

impl MultiSelectField {
    /// The MultiSelectField part of a subclass (PHP `parent::__construct($name, $title, $source)`).
    pub fn parent(name: &str, title: Option<PhpValue>, source: PhpValue) -> MultiSelectField {
        let mut select_field = SelectField::parent(name, title, source);
        select_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_MULTISELECT.into());
        MultiSelectField { select_field, default_items: vec![] }
    }

    /// MultiSelectField::setDefaultItems()
    pub fn set_default_items(&mut self, items: PhpValue) {
        self.default_items = select_field::get_list_values(items);
    }

    /// MultiSelectField::stringEncode()
    pub fn string_encode(value: &[PhpValue]) -> PhpValue {
        if value.is_empty() { PhpValue::Null } else { PhpValue::Str(PhpValue::list(value.to_vec()).json_encode()) }
    }

    /// MultiSelectField::csvEncode()
    pub fn csv_encode(value: &[PhpValue]) -> PhpValue {
        if value.is_empty() {
            return PhpValue::Null;
        }
        PhpValue::Str(value.iter().map(|x| x.to_php_string().replace(',', "")).collect::<Vec<_>>().join(","))
    }

    /// MultiSelectField::csvDecode()
    pub fn csv_decode(value: &str) -> Vec<PhpValue> {
        if value.is_empty() || value == "0" {
            return vec![];
        }
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| regex::Regex::new(r"\s*,\s*").unwrap());
        re.split(crate::view::dbfield::php_trim(value)).map(PhpValue::str).collect()
    }
}

/// `$record->$name()->setByIDList($ids)` of a many_many relation (None: the record has no such relation)
pub fn save_relation_ids(
    ds: &crate::orm::DataStore,
    record: &crate::orm::data_object::DataObject,
    name: &str,
    ids: &[i64],
) -> Option<Result<(), crate::orm::data_object::OrmError>> {
    relation_list(record, name).map(|list| list.set_by_id_list(ds, ids))
}

/// `$record->$name()` of a many_many / belongs_many_many relation
pub fn relation_list(record: &crate::orm::data_object::DataObject, name: &str) -> Option<crate::orm::many_many_list::ManyManyList> {
    crate::orm::many_many_list::ManyManyList::for_relation(record, name)
}

/// MultiSelectField::saveInto(): a relation gets setByIDList() of the values, a field the stringEncode()d values
pub fn save_into<T: MultiSelect + ?Sized>(
    this: &T,
    ds: &crate::orm::DataStore,
    record: &mut crate::orm::data_object::DataObject,
) -> Result<(), crate::orm::data_object::OrmError> {
    use crate::orm::data_object_schema::DataObjectSchema;
    let name = this.get_name();
    if name.is_empty() {
        return Ok(());
    }
    let items = this.get_value_array();
    let ids: Vec<i64> = items.iter().map(|v| v.to_int()).collect();
    if let Some(r) = save_relation_ids(ds, record, &name, &ids) {
        return r;
    }
    if DataObjectSchema::has_many_component(record.class(), &name).is_some() {
        return Err(crate::orm::data_object::OrmError::logic(format!("HasManyList::setByIDList() of {name} is not ported")));
    }
    if DataObjectSchema::field_spec(record.class(), &name).is_some() {
        record.set_casted_field(ds, &name, MultiSelectField::string_encode(&items));
    }
    Ok(())
}

/// the MultiSelectField part of a field
pub trait MultiSelect: FormFieldTrait {
    /// The embedded MultiSelectField.
    fn multi_select(&self) -> &MultiSelectField;
    /// The embedded MultiSelectField, mutably.
    fn multi_select_mut(&mut self) -> &mut MultiSelectField;

    /// MultiSelectField::getValueArray()
    fn get_value_array(&self) -> Vec<PhpValue> {
        select_field::get_list_values(self.get_formatted_value())
    }

    /// SelectField::getDisabledItems() (ListboxField keeps the raw items)
    fn get_disabled_items(&self) -> Vec<PhpValue> {
        self.multi_select().select_field.disabled_items.clone()
    }
}

/// MultiSelectField::getValueForValidation(): numeric strings are cast to matching source keys
pub fn get_value_for_validation<T: MultiSelect + ?Sized>(this: &T) -> PhpValue {
    let value = this.get_value();
    let PhpValue::Array(items) = value else { return value };
    let sf = &this.multi_select().select_field;
    PhpValue::Array(
        items
            .into_iter()
            .map(|(k, v)| {
                let v = if matches!(v, PhpValue::Str(_)) && v.is_numeric() { sf.cast_submitted_value(v) } else { v };
                (k, v)
            })
            .collect(),
    )
}

/// MultiSelectField::setSubmittedValue(): `['']` is null
pub fn set_submitted_value(this: &mut dyn FormFieldTrait, value: PhpValue) {
    let value = if value == PhpValue::list(vec![PhpValue::str("")]) { PhpValue::Null } else { value };
    form_field::set_submitted_value(this, value)
}


/// `in_array($needle, $haystack)` (loose)
pub fn in_list(needle: &PhpValue, haystack: &[PhpValue]) -> bool {
    needle.in_array(haystack, false)
}

/// MultiSelectField::performReadonlyTransformation(): a LookupField copy with the source (and default items when
/// nothing is selected)
pub fn perform_readonly_transformation<T: MultiSelect + ?Sized>(this: &T) -> super::form_field::FieldRc {
    let field = form_field::casted_copy(
        this.as_dyn(),
        form_field::rc(super::lookup_field::LookupField::new(&this.base().name, None, PhpValue::arr(), PhpValue::Null)),
    );
    {
        let mut f = field.borrow_mut();
        if let Some(l) = f.downcast_mut::<super::lookup_field::LookupField>() {
            l.multi_select_field.select_field.set_source(this.multi_select().select_field.source.clone());
        }
        f.set_readonly(true);
        let defaults = &this.multi_select().default_items;
        if this.get_value_array().is_empty() && !defaults.is_empty() {
            f.set_value(PhpValue::list(defaults.clone()));
        }
    }
    field
}
