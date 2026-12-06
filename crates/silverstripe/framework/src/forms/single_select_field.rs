//! `SilverStripe\Forms\SingleSelectField` – abstract select field with one value and an optional empty option.

use super::form_field::{self, FormFieldTrait};
use super::select_field::{self, SelectField};
use crate::php_serialize::{Key, PhpValue};

/// PHP class name `SilverStripe\Forms\SingleSelectField`.
pub const SINGLE_SELECT_FIELD: &str = "SilverStripe\\Forms\\SingleSelectField";

/// `SingleSelectField`: abstract select field with one value and an optional empty option.
#[derive(Clone)]
pub struct SingleSelectField {
    /// The parent class part (`SelectField`); PHP inheritance is modelled by embedding.
    pub select_field: SelectField,
    /// `$hasEmptyDefault`: render an empty option first instead of selecting the first source item.
    pub has_empty_default: bool,
    /// `$emptyString`: the title of the empty option (e.g. "Select...").
    pub empty_string: String,
}

impl SingleSelectField {
    /// The SingleSelectField part of a subclass (PHP `parent::__construct($name, $title, $source)`).
    pub fn parent(name: &str, title: Option<PhpValue>, source: PhpValue) -> SingleSelectField {
        let mut select_field = SelectField::parent(name, title, source);
        select_field.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_SINGLESELECT.into());
        SingleSelectField { select_field, has_empty_default: false, empty_string: String::new() }
    }

    /// SingleSelectField::setEmptyString()
    pub fn set_empty_string(&mut self, s: &str) {
        self.has_empty_default = true;
        self.empty_string = s.into();
    }
}

/// the SingleSelectField part of a field and its (virtual) getHasEmptyDefault()
pub trait SingleSelect: FormFieldTrait {
    /// The embedded SingleSelectField.
    fn single_select(&self) -> &SingleSelectField;
    /// The embedded SingleSelectField, mutably.
    fn single_select_mut(&mut self) -> &mut SingleSelectField;
    /// SingleSelectField::getHasEmptyDefault()
    fn get_has_empty_default(&self) -> bool {
        self.single_select().has_empty_default
    }
}

/// SingleSelectField::getDefaultValue()
pub fn get_default_value<T: SingleSelect + ?Sized>(this: &T) -> PhpValue {
    let value = this.get_value();
    let valid = this.single_select().select_field.get_valid_values();
    if value.is_null() || !value.in_array(&valid, false) {
        if this.get_has_empty_default() {
            return PhpValue::str("");
        }
        return valid.into_iter().next().unwrap_or(PhpValue::Null);
    }
    value
}

/// SingleSelectField::getSchemaStateDefaults()
pub fn get_schema_state_defaults<T: SingleSelect + ?Sized>(this: &T) -> PhpValue {
    let mut data = select_field::get_schema_state_defaults(this.as_dyn(), &this.single_select().select_field);
    data.set("value", get_default_value(this));
    data
}

/// SingleSelectField::getSchemaDataDefaults()
pub fn get_schema_data_defaults<T: SingleSelect + ?Sized>(this: &T) -> PhpValue {
    let mut data = form_field::get_schema_data_defaults(this.as_dyn());
    let has = this.get_has_empty_default();
    let d = data.get_mut("data").unwrap();
    d.set("hasEmptyDefault", PhpValue::Bool(has));
    d.set("emptyString", if has { PhpValue::str(this.single_select().empty_string.as_str()) } else { PhpValue::Null });
    data
}

/// SingleSelectField::getValueForValidation()
pub fn get_value_for_validation<T: SingleSelect + ?Sized>(this: &T) -> PhpValue {
    let value = this.get_value();
    if value == PhpValue::str("") && this.get_has_empty_default() {
        return PhpValue::Null;
    }
    this.single_select().select_field.cast_submitted_value(value)
}

/// SingleSelectField::getSourceEmpty()
pub fn get_source_empty<T: SingleSelect + ?Sized>(this: &T) -> PhpValue {
    let ss = this.single_select();
    if this.get_has_empty_default() {
        PhpValue::Array(vec![(Key::Str(String::new()), PhpValue::str(ss.empty_string.as_str()))]).union(&ss.select_field.source)
    } else {
        ss.select_field.source.clone()
    }
}

/// SingleSelectField::performReadonlyTransformation(): a SingleLookupField copy with the source
pub fn perform_readonly_transformation<T: SingleSelect + ?Sized>(this: &T) -> super::form_field::FieldRc {
    let field = form_field::casted_copy(
        this.as_dyn(),
        form_field::rc(super::single_lookup_field::SingleLookupField::new(&this.base().name, None, PhpValue::arr(), PhpValue::Null)),
    );
    {
        let mut f = field.borrow_mut();
        if let Some(l) = f.downcast_mut::<super::single_lookup_field::SingleLookupField>() {
            l.single_select_field.select_field.set_source(this.single_select().select_field.source.clone());
        }
        f.set_readonly(true);
    }
    field
}
