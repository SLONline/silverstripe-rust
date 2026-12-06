//! `SilverStripe\Forms\LookupField` – the read-only version of a MultiSelectField: the titles of the selected
//! values with a hidden input.

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::multi_select_field::{self, MultiSelect, MultiSelectField, MULTI_SELECT_FIELD};
use super::select_field::SELECT_FIELD;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::raw2xml;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\LookupField`.
pub const LOOKUP_FIELD: &str = "SilverStripe\\Forms\\LookupField";
const ANCESTRY: &[&str] = &[LOOKUP_FIELD, MULTI_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `LookupField`: the read-only version of a MultiSelectField: the titles of the selected values with a hidden input.
#[derive(Clone)]
pub struct LookupField {
    /// The parent class part (`MultiSelectField`); PHP inheritance is modelled by embedding.
    pub multi_select_field: MultiSelectField,
}

impl LookupField {
    /// MultiSelectField::__construct($name, $title = null, $source = [], $value = null) with `$readonly = true`
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue) -> LookupField {
        let mut msf = MultiSelectField::parent(name, title, source);
        msf.select_field.form_field.schema_component = Some("LookupField".into());
        msf.select_field.form_field.readonly = true;
        let mut f = LookupField { multi_select_field: msf };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }
}

/// ArrayLib::flatten($array) – nested option groups flattened, keys kept
pub fn flatten(source: &PhpValue) -> PhpValue {
    let mut out = PhpValue::arr();
    fn walk(v: &PhpValue, out: &mut PhpValue) {
        for (k, v) in v.entries() {
            if v.is_array() {
                walk(v, out);
            } else {
                out.set_key(k.clone(), v.clone());
            }
        }
    }
    walk(source, &mut out);
    out
}

/// the "(none)" placeholder of the lookup fields
pub fn none_label(r: &Renderer) -> String {
    format!("<i>({})</i>", r.engine.i18n.t("SilverStripe\\Forms\\FormField.NONE", "none", &[]))
}

impl MultiSelect for LookupField {
    fn multi_select(&self) -> &MultiSelectField {
        &self.multi_select_field
    }
    fn multi_select_mut(&mut self) -> &mut MultiSelectField {
        &mut self.multi_select_field
    }
}

impl FormFieldTrait for LookupField {
    /// saveInto() does nothing
    fn save_into(&self, _ds: &crate::orm::DataStore, _record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        Ok(())
    }
    crate::form_field_boilerplate!(multi_select_field.select_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// LookupField::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let source = flatten(&self.multi_select_field.select_field.source);
        let mut values: Vec<PhpValue> = self.get_value_array();
        let mut mapped: Vec<String> = vec![];
        for value in &values {
            if let Some(title) = source.get(&value.to_php_string()).filter(|t| !t.is_null()) {
                mapped.push(raw2xml(&title.to_php_string()));
            }
        }
        let value = &self.multi_select_field.select_field.form_field.value;
        if value.truthy() && value.is_string() && mapped.is_empty() {
            mapped.push(raw2xml(crate::view::dbfield::php_trim(&value.to_php_string())));
            values = vec![];
        }
        let (attr_value, input_value) = if !mapped.is_empty() {
            (mapped.join(", "), values.iter().map(PhpValue::to_php_string).collect::<Vec<_>>().join(", "))
        } else {
            (none_label(r), String::new())
        };
        props.insert("AttrValue".into(), Value::html(attr_value));
        props.insert("InputValue".into(), Value::text(input_value));
        form_field::field(self, r, props)
    }
    /// LookupField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    /// LookupField::Type()
    fn type_(&self) -> Option<String> {
        Some("lookup readonly".into())
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        super::select_field::get_schema_state_defaults(self, &self.multi_select_field.select_field)
    }
    fn get_attributes(&self) -> PhpValue {
        super::select_field::get_attributes(self)
    }
    fn get_value_for_validation(&self) -> PhpValue {
        multi_select_field::get_value_for_validation(self)
    }
}
