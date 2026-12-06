//! `SilverStripe\Forms\TextField` – a single-line text input.

use super::form_field::{self, FormField, FormFieldTrait};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\TextField`.
pub const TEXT_FIELD: &str = "SilverStripe\\Forms\\TextField";
const ANCESTRY: &[&str] = &[TEXT_FIELD, form_field::FORM_FIELD];

/// `TextField`: a single-line text input.
#[derive(Clone)]
pub struct TextField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$maxLength`: the `maxlength` attribute and validation limit (None: none).
    pub max_length: Option<i64>,
    /// `$tip` (TippableFieldInterface)
    pub tip: Option<super::tip::Tip>,
}

impl TextField {
    /// TextField::__construct($name, $title = null, $value = '', $maxLength = null)
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, max_length: Option<i64>) -> TextField {
        let mut f = TextField::parent(name, title, max_length);
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// the TextField part of a subclass (constructor without setValue())
    pub fn parent(name: &str, title: Option<PhpValue>, max_length: Option<i64>) -> TextField {
        let mut form_field = FormField::new(name, title);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_TEXT.into());
        TextField { form_field, max_length: max_length.filter(|m| *m != 0), tip: None }
    }
}

impl FormFieldTrait for TextField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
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
}

/// TextField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait, tf: &TextField) -> PhpValue {
    let mut attributes = form_field::get_attributes(this);
    if let Some(max) = tf.max_length {
        attributes.set("maxLength", PhpValue::Int(max));
        if !attributes.has_key("size") {
            attributes.set("size", PhpValue::Int(max.min(30)));
        }
    }
    attributes
}

/// TextField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, tf: &TextField) -> PhpValue {
    let mut data = form_field::get_schema_data_defaults(this);
    data.get_mut("data").unwrap().set("maxlength", tf.max_length.into());
    if let Some(tip) = &tf.tip {
        data.set("tip", tip.get_tip_schema());
    }
    data
}

/// TextField::getSchemaValidation()
pub fn get_schema_validation(this: &dyn FormFieldTrait, tf: &TextField) -> PhpValue {
    let mut rules = form_field::get_schema_validation(this);
    if let Some(max) = tf.max_length {
        rules.set("max", PhpValue::assoc(vec![("length", PhpValue::Int(max))]));
    }
    rules
}


impl super::tippable_field_interface::TippableFieldInterface for TextField {
    /// TextField::getTip()
    fn get_tip(&self) -> Option<&super::tip::Tip> {
        self.tip.as_ref()
    }
    /// TextField::setTip()
    fn set_tip(&mut self, tip: Option<super::tip::Tip>) {
        self.tip = tip;
    }
}

/// The arg calls of TextField's `$field_validators`: getMaxLength()
pub fn validator_arg(tf: &TextField, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
    match method {
        "getmaxlength" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(tf.max_length.map(PhpValue::Int).unwrap_or(PhpValue::Null))),
        _ => None,
    }
}
