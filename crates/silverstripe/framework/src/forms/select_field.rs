//! `SilverStripe\Forms\SelectField` – abstract base of fields that pick from a `$source` map.

use super::form_field::{self, FormField, FormFieldTrait};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\SelectField`.
pub const SELECT_FIELD: &str = "SilverStripe\\Forms\\SelectField";

/// `SelectField`: abstract base of fields that pick from a `$source` map.
#[derive(Clone)]
pub struct SelectField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// the source map (`value => title`)
    pub source: PhpValue,
    /// `$disabledItems`: the values of the options that are disabled.
    pub disabled_items: Vec<PhpValue>,
    /// GroupedDropdownField::getSourceValues(): the keys of the nested option groups (array_walk_recursive())
    pub grouped_source_values: bool,
}

impl SelectField {
    /// SelectField::__construct($name, $title = null, $source = [], $value = null) without setValue()
    pub fn parent(name: &str, title: Option<PhpValue>, source: PhpValue) -> SelectField {
        let title = title.unwrap_or_else(|| PhpValue::str(name));
        SelectField { form_field: FormField::new(name, Some(title)), source: get_list_map(source), disabled_items: vec![], grouped_source_values: false }
    }

    /// SelectField::setDisabledItems()
    pub fn set_disabled_items(&mut self, items: PhpValue) {
        self.disabled_items = get_list_values(items);
    }

    /// SelectField::setSource()
    pub fn set_source(&mut self, source: PhpValue) {
        self.source = get_list_map(source);
    }

    /// SelectField::getSourceValues()
    pub fn get_source_values(&self) -> Vec<PhpValue> {
        if self.grouped_source_values {
            // Flatten values
            fn walk(source: &PhpValue, values: &mut Vec<PhpValue>) {
                for (k, v) in source.entries() {
                    if v.is_array() {
                        walk(&v, values);
                    } else {
                        values.push(k.to_value());
                    }
                }
            }
            let mut values = vec![];
            walk(&self.source, &mut values);
            return values;
        }
        self.source.keys()
    }

    /// SelectField::getValidValues() – array_diff() compares as strings
    pub fn get_valid_values(&self) -> Vec<PhpValue> {
        let disabled: Vec<String> = self.disabled_items.iter().map(|d| d.to_php_string()).collect();
        self.get_source_values().into_iter().filter(|v| !disabled.contains(&v.to_php_string())).collect()
    }

    /// SelectField::castSubmittedValue(): a numeric string matching an (int) source key becomes that key
    pub fn cast_submitted_value(&self, value: PhpValue) -> PhpValue {
        let PhpValue::Str(s) = &value else { return value };
        if !value.is_numeric() {
            return value;
        }
        for sv in self.get_source_values() {
            if sv.to_php_string() == *s {
                return sv;
            }
        }
        value
    }
}

/// SelectField::getListMap() – arrays only (SS_List / Map come with the ORM)
pub fn get_list_map(source: PhpValue) -> PhpValue {
    if source.is_array() { source } else { PhpValue::arr() }
}

/// SelectField::getListValues()
pub fn get_list_values(values: PhpValue) -> Vec<PhpValue> {
    if !values.truthy() {
        return vec![];
    }
    match values {
        PhpValue::Array(_) => values.values(),
        PhpValue::Str(s) => vec![PhpValue::Str(crate::view::dbfield::php_trim(&s).to_string())],
        v => vec![v],
    }
}

/// SelectField::isSelectedValue()
pub fn is_selected_value(data_value: &PhpValue, user_value: &PhpValue) -> bool {
    if data_value == user_value {
        return true;
    }
    if *data_value == PhpValue::str("") && user_value.is_null() {
        return true;
    }
    if data_value.is_array() || user_value.is_array() {
        return false;
    }
    if data_value.truthy() {
        return data_value.loose_eq(user_value);
    }
    data_value.to_php_string() == user_value.to_php_string()
}

/// SelectField::isDisabledValue()
pub fn is_disabled_value(this: &dyn FormFieldTrait, sf: &SelectField, value: &PhpValue) -> bool {
    if this.is_disabled() {
        return true;
    }
    value.in_array(&sf.disabled_items, false)
}

/// SelectField::getSchemaStateDefaults()
pub fn get_schema_state_defaults(this: &dyn FormFieldTrait, sf: &SelectField) -> PhpValue {
    let mut data = form_field::get_schema_state_defaults(this);
    let source = sf
        .source
        .entries()
        .iter()
        .map(|(k, title)| {
            let value = k.to_value();
            let disabled = value.in_array(&sf.disabled_items, false);
            PhpValue::assoc(vec![("value", value), ("title", title.clone()), ("disabled", PhpValue::Bool(disabled))])
        })
        .collect();
    data.set("source", PhpValue::list(source));
    data
}

/// SelectField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait) -> PhpValue {
    form_field::get_attributes(this).merge(&PhpValue::assoc(vec![("type", PhpValue::Null), ("value", PhpValue::Null)]))
}


/// The arg calls of SelectField's `$field_validators`: getValidValues()
pub fn validator_arg(sf: &SelectField, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
    match method {
        "getvalidvalues" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(PhpValue::list(sf.get_valid_values()))),
        _ => None,
    }
}
