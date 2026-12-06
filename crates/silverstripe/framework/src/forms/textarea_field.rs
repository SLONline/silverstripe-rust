//! `SilverStripe\Forms\TextareaField` – multi-line text.

use super::form_field::{self, FormField, FormFieldTrait};
use crate::core::convert::htmlentities_compat;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\TextareaField`.
pub const TEXTAREA_FIELD: &str = "SilverStripe\\Forms\\TextareaField";
const ANCESTRY: &[&str] = &[TEXTAREA_FIELD, form_field::FORM_FIELD];

/// `TextareaField`: multi-line text.
#[derive(Clone)]
pub struct TextareaField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$rows`: visible number of text lines (default 5).
    pub rows: i64,
    /// `$cols`: visible number of text columns (default 20).
    pub cols: i64,
    /// `$maxLength`: the `maxlength` attribute (None: none).
    pub max_length: Option<i64>,
}

impl TextareaField {
    /// FormField::__construct($name, $title = null, $value = null)
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue) -> TextareaField {
        let mut f = TextareaField::parent(name, title);
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// The TextareaField part of a subclass (PHP `parent::__construct($name, $title)`).
    pub fn parent(name: &str, title: Option<PhpValue>) -> TextareaField {
        let mut form_field = FormField::new(name, title);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_TEXT.into());
        TextareaField { form_field, rows: 5, cols: 20, max_length: None }
    }
}

impl FormFieldTrait for TextareaField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn type_(&self) -> Option<String> {
        Some(type_(self))
    }
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self, self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self, self)
    }
    fn get_schema_validation(&self) -> PhpValue {
        get_schema_validation(self, self)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        validator_arg(self, method)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, name, args, r)
    }
}

/// TextareaField::Type()
pub fn type_(this: &dyn FormFieldTrait) -> String {
    let parent = form_field::type_(this);
    if this.base().readonly { format!("{parent} readonly") } else { parent }
}

/// TextareaField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait, ta: &TextareaField) -> PhpValue {
    let mut attributes = form_field::get_attributes(this).merge(&PhpValue::assoc(vec![
        ("rows", PhpValue::Int(ta.rows)),
        ("cols", PhpValue::Int(ta.cols)),
        ("value", PhpValue::Null),
        ("type", PhpValue::Null),
    ]));
    if let Some(max) = ta.max_length.filter(|m| *m != 0) {
        attributes.set("maxlength", PhpValue::Int(max));
    }
    attributes
}

/// TextareaField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, ta: &TextareaField) -> PhpValue {
    let mut data = form_field::get_schema_data_defaults(this);
    let d = data.get_mut("data").unwrap();
    d.set("rows", PhpValue::Int(ta.rows));
    d.set("columns", PhpValue::Int(ta.cols));
    d.set("maxlength", ta.max_length.into());
    data
}

/// TextareaField::getSchemaValidation()
pub fn get_schema_validation(this: &dyn FormFieldTrait, ta: &TextareaField) -> PhpValue {
    let mut rules = form_field::get_schema_validation(this);
    if let Some(max) = ta.max_length.filter(|m| *m != 0) {
        rules.set("max", PhpValue::assoc(vec![("length", PhpValue::Int(max))]));
    }
    rules
}


/// TextareaField template lookups
pub fn lookup(this: &dyn FormFieldTrait, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let ta = this.downcast_ref::<TextareaField>();
    Some(match name {
        // TextareaField::getFormattedValueEntities() – HTMLFragment
        "formattedvalueentities" | "getformattedvalueentities" => {
            Value::html(htmlentities_compat(&this.get_formatted_value().to_php_string()))
        }
        "rows" | "getrows" if ta.is_some() => Value::Int(ta.unwrap().rows),
        "columns" | "getcolumns" if ta.is_some() => Value::Int(ta.unwrap().cols),
        _ => return form_field::lookup(this, name, args, r),
    })
}

/// The arg calls of TextareaField's `$field_validators`: getMaxLength()
pub fn validator_arg(ta: &TextareaField, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
    match method {
        "getmaxlength" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(ta.max_length.map(PhpValue::Int).unwrap_or(PhpValue::Null))),
        _ => None,
    }
}
